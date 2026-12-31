use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, RwLock},
};

use crate::{
    contracts::{
        container::Container as _,
        view::{
            Factory as ContractFactory, View as ContractView, ViewCallback as ContractCallback,
        },
    },
    support::facades::current_container,
};

use super::{
    Component, ComponentOutput, DataLayers, Engine, FileViewFinder, Format, FragmentSelection,
    Template, View, ViewBinding, ViewData, ViewError, ViewFile, ViewFinder, ViewOrigin, ViewResult,
    ViewSource, ViewValue,
    compilers::BladeCompiler,
    component::ResolvedComponent,
    engines::EngineResolver,
    file_view_finder::{relative_name, valid_segment},
    rendering::{RenderContext, render_error},
};

/// Creates named views from the application's finder and engines.
#[derive(Clone)]
pub struct Factory {
    finder: Arc<FileViewFinder>,
    engines: Arc<EngineResolver>,
    events: Arc<RwLock<ViewEvents>>,
    embedded: HashMap<String, &'static str>,
    owner: std::sync::Weak<crate::container::Container>,
    #[cfg(feature = "minijinja")]
    minijinja: Arc<super::MiniJinja>,
}

#[derive(Default)]
pub(crate) struct SharedViewData(std::sync::Mutex<HashMap<usize, SharedViewEntry>>);

struct SharedViewEntry {
    _events: Arc<RwLock<ViewEvents>>,
    data: Arc<std::sync::Mutex<ViewData>>,
}

enum ResolvedSource<'a> {
    File(ViewFile),
    Embedded { name: &'a str, source: &'static str },
}

type ComponentResolver = Arc<dyn Fn(&ViewData) -> ViewResult<ResolvedComponent> + Send + Sync>;

type ViewCallback = Arc<dyn Fn(&mut View) -> ViewResult<()> + Send + Sync>;
type ViewService = Arc<dyn Fn() -> ViewResult<ViewValue> + Send + Sync>;

#[derive(Default)]
struct ViewEvents {
    shared: ViewData,
    application_data: HashSet<String>,
    application_namespaces: HashSet<String>,
    application_engines: HashSet<String>,
    engines: HashMap<String, Arc<dyn Engine>>,
    #[cfg(feature = "minijinja")]
    package_minijinja: Vec<super::jinja::Configure>,
    #[cfg(feature = "minijinja")]
    application_minijinja: Vec<super::jinja::Configure>,
    creators: Vec<(String, ViewCallback)>,
    composers: Vec<(String, ViewCallback)>,
    components: HashMap<String, ComponentResolver>,
    anonymous_namespaces: HashMap<String, String>,
    anonymous_paths: HashMap<Option<String>, Vec<String>>,
    services: HashMap<String, ViewService>,
}

impl Factory {
    /// Exposes a typed application service as template data.
    pub fn register_view_service<T>(
        &self,
        name: &str,
        expose: impl Fn(&T) -> ViewResult<ViewValue> + Send + Sync + 'static,
    ) -> ViewResult<()>
    where
        T: ?Sized + Send + Sync + 'static,
    {
        if name.trim().is_empty() {
            return Err(ViewError::InvalidName);
        }
        self.events.write().unwrap().services.insert(
            name.to_owned(),
            Arc::new(move || {
                let container = current_container().ok_or_else(|| {
                    render_error("Blade service injection requires an application container.")
                })?;
                let service = container
                    .make::<T>()
                    .map_err(|error| ViewError::RenderFailed(Box::new(error)))?;
                expose(service.as_ref())
            }),
        );
        Ok(())
    }

    pub(super) fn view_service(&self, name: &str) -> ViewResult<ViewValue> {
        let service = self
            .events
            .read()
            .unwrap()
            .services
            .get(name)
            .cloned()
            .ok_or_else(|| render_error("Blade view service was not registered."))?;
        service()
    }

    pub fn new(mut finder: FileViewFinder, compiled: PathBuf) -> Self {
        finder
            .add_extension("blade.html")
            .expect("valid Blade extension");
        Self {
            finder: Arc::new(finder),
            engines: Arc::new(EngineResolver::new(compiled)),
            events: Arc::default(),
            embedded: HashMap::new(),
            owner: std::sync::Weak::new(),
            #[cfg(feature = "minijinja")]
            minijinja: Arc::default(),
        }
    }

    pub(crate) fn with_embedded_namespace(
        mut self,
        namespace: &str,
        views: &[(&str, &'static str)],
    ) -> Self {
        let paths: Vec<_> = self
            .finder
            .paths()
            .iter()
            .map(|root| root.join("vendor").join(namespace))
            .collect();
        let hints: Vec<_> = paths.iter().map(PathBuf::as_path).collect();
        self.finder
            .append_hints(namespace, &hints)
            .expect("valid embedded namespace");
        self.embedded.extend(
            views
                .iter()
                .map(|(name, source)| (format!("{namespace}::{name}"), *source)),
        );
        self
    }

    fn source(&self, name: &str) -> ViewResult<ResolvedSource<'_>> {
        match self.finder.source(name) {
            Ok(source) => Ok(ResolvedSource::File(source)),
            Err(ViewError::NotFound) => self
                .embedded
                .get_key_value(name.trim())
                .map(|(name, &source)| ResolvedSource::Embedded { name, source })
                .ok_or(ViewError::NotFound),
            Err(error) => Err(error),
        }
    }

    pub fn make(&self, name: impl Into<Cow<'static, str>>, data: ViewData) -> ViewResult<View> {
        let name = name.into();
        self.create(name, data)
    }

    pub fn first(&self, names: &[&str], data: ViewData) -> ViewResult<View> {
        for name in names {
            match self.source(name) {
                Ok(_) => return self.create((*name).to_owned().into(), data),
                Err(ViewError::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
        Err(ViewError::NotFound)
    }

    pub fn render_when(&self, condition: bool, view: &str, data: &ViewData) -> ViewResult<String> {
        if condition {
            self.render(view, data)
        } else {
            Ok(String::new())
        }
    }

    pub fn render_unless(
        &self,
        condition: bool,
        view: &str,
        data: &ViewData,
    ) -> ViewResult<String> {
        self.render_when(!condition, view, data)
    }

    /// 键可为整数或字符串；每次迭代仅传入 key 和指定的变量。
    pub fn render_each(
        &self,
        view: &str,
        data: impl IntoIterator<Item = (ViewValue, ViewValue)>,
        iterator: &str,
        empty: &str,
    ) -> ViewResult<String> {
        let mut output = String::new();
        let mut any = false;
        for (key, value) in data {
            any = true;
            output.push_str(&self.render(
                view,
                &[("key".into(), key), (iterator.into(), value)].into(),
            )?);
        }
        if any {
            Ok(output)
        } else if let Some(raw) = empty.strip_prefix("raw|") {
            Ok(raw.into())
        } else {
            self.render(empty, &ViewData::new())
        }
    }

    pub(crate) fn with_owner(
        mut self,
        owner: std::sync::Weak<crate::container::Container>,
    ) -> Self {
        self.owner = owner;
        self
    }

    fn shared_data(&self) -> Option<Arc<std::sync::Mutex<ViewData>>> {
        let owner = self.owner.upgrade().filter(|owner| {
            owner.has_active_scope() && !crate::foundation::Application::is_bootstrapping(owner)
        })?;
        let state = owner.make::<SharedViewData>().ok()?;
        let mut entries = state.0.lock().unwrap();
        Some(
            entries
                .entry(Arc::as_ptr(&self.events) as usize)
                .or_insert_with(|| SharedViewEntry {
                    _events: self.events.clone(),
                    data: Arc::default(),
                })
                .data
                .clone(),
        )
    }

    pub fn get_shared(&self) -> ViewData {
        let mut data = self.events.read().unwrap().shared.clone();
        if let Some(request) = self.shared_data() {
            data.extend(request.lock().unwrap().clone());
        }
        data
    }

    pub fn exists(&self, name: &str) -> bool {
        self.source(name).is_ok()
    }

    pub fn share(&self, key: impl Into<String>, value: impl Into<ViewValue>) {
        if let Some(data) = self.shared_data() {
            data.lock().unwrap().insert(key.into(), value.into());
        } else {
            self.events
                .write()
                .unwrap()
                .shared
                .insert(key.into(), value.into());
        }
    }

    pub(super) fn share_globally(&self, data: ViewData, origin: ViewOrigin) {
        let mut events = self.events.write().unwrap();
        for (key, value) in data {
            if origin == ViewOrigin::Application {
                events.application_data.insert(key.clone());
            } else if events.application_data.contains(&key) {
                continue;
            }
            events.shared.insert(key, value);
        }
    }

    pub(super) fn configure_namespace(
        &self,
        name: &str,
        source: ViewSource,
        origin: ViewOrigin,
    ) -> ViewResult<()> {
        let mut events = self.events.write().unwrap();
        if origin == ViewOrigin::Package && events.application_namespaces.contains(name) {
            return Ok(());
        }
        self.finder.configure_namespace(name, source)?;
        if origin == ViewOrigin::Application {
            events.application_namespaces.insert(name.to_owned());
        }
        Ok(())
    }

    pub(super) fn register_engine(
        &self,
        extension: &str,
        engine: Arc<dyn Engine>,
        origin: ViewOrigin,
    ) -> ViewResult<()> {
        let mut events = self.events.write().unwrap();
        if origin == ViewOrigin::Package && events.application_engines.contains(extension) {
            return Ok(());
        }
        self.finder.register_extension(extension, origin)?;
        if origin == ViewOrigin::Application {
            events.application_engines.insert(extension.to_owned());
        }
        events.engines.insert(extension.to_owned(), engine);
        Ok(())
    }

    #[cfg(feature = "minijinja")]
    pub(super) fn configure_minijinja(
        &self,
        config: Vec<super::jinja::Configure>,
        origin: ViewOrigin,
    ) {
        if config.is_empty() {
            return;
        }
        let mut events = self.events.write().unwrap();
        match origin {
            ViewOrigin::Application => events.application_minijinja.extend(config),
            ViewOrigin::Package => events.package_minijinja.extend(config),
        }
        self.finder.flush();
    }

    pub fn creator(
        &self,
        name: impl Into<String>,
        callback: impl Fn(&mut View) -> ViewResult<()> + Send + Sync + 'static,
    ) {
        self.events
            .write()
            .unwrap()
            .creators
            .push((name.into(), Arc::new(callback)));
    }

    pub fn composer(
        &self,
        name: impl Into<String>,
        callback: impl Fn(&mut View) -> ViewResult<()> + Send + Sync + 'static,
    ) {
        self.events
            .write()
            .unwrap()
            .composers
            .push((name.into(), Arc::new(callback)));
    }

    pub fn component<C: Component>(
        &self,
        name: impl Into<String>,
        resolve: impl Fn(&ViewData) -> ViewResult<C> + Send + Sync + 'static,
    ) {
        self.events.write().unwrap().components.insert(
            name.into(),
            Arc::new(move |data| {
                let component = resolve(data)?;
                if !component.should_render() {
                    return Ok(ResolvedComponent::Hidden);
                }
                let output = component.render()?;
                Ok(ResolvedComponent::Visible {
                    output: Box::new(output),
                    data: component.data(),
                })
            }),
        );
    }

    pub(super) fn resolve_component(
        &self,
        name: &str,
        properties: &ViewData,
    ) -> ViewResult<Option<ResolvedComponent>> {
        let resolver = self.events.read().unwrap().components.get(name).cloned();
        resolver.map(|resolver| resolver(properties)).transpose()
    }

    /// Registers a filesystem directory for anonymous Blade components.
    pub fn anonymous_component_path(&self, path: &Path, prefix: Option<&str>) -> ViewResult<()> {
        if prefix.is_some_and(|prefix| !valid_segment(prefix)) {
            return Err(ViewError::InvalidName);
        }
        let mount = format!("anonymous-components-{:032x}", fastrand::u128(..));
        self.finder.append_hints(&mount, &[path])?;
        self.events
            .write()
            .unwrap()
            .anonymous_paths
            .entry(prefix.map(str::to_owned))
            .or_default()
            .push(mount);
        Ok(())
    }

    /// Maps an anonymous component prefix to a directory within the view roots.
    pub fn anonymous_component_namespace(
        &self,
        directory: &str,
        prefix: Option<&str>,
    ) -> ViewResult<()> {
        let prefix = prefix.unwrap_or(directory);
        let directory = directory.trim().trim_matches('/');
        if !valid_segment(prefix) {
            return Err(ViewError::InvalidName);
        }
        relative_name(directory)?;
        self.events
            .write()
            .unwrap()
            .anonymous_namespaces
            .insert(prefix.to_owned(), directory.replace('/', "."));
        Ok(())
    }

    fn anonymous_component_candidates(&self, name: &str) -> Vec<String> {
        let (prefix, name) = name
            .split_once("::")
            .map_or((None, name), |(prefix, name)| (Some(prefix), name));
        let mut bases = vec![prefix.map_or_else(
            || format!("components.{name}"),
            |prefix| format!("{prefix}::components.{name}"),
        )];
        let events = self.events.read().unwrap();
        if let Some(directory) = prefix.and_then(|prefix| events.anonymous_namespaces.get(prefix)) {
            bases.push(format!("{directory}.{name}"));
        }
        if let Some(mounts) = events.anonymous_paths.get(&prefix.map(str::to_owned)) {
            bases.extend(mounts.iter().map(|mount| format!("{mount}::{name}")));
        }
        let leaf = name.rsplit('.').next().unwrap_or(name);
        bases
            .into_iter()
            .flat_map(|base| {
                let index = format!("{base}.index");
                let directory = format!("{base}.{leaf}");
                [base, index, directory]
            })
            .collect()
    }

    pub(super) fn render_component(
        &self,
        name: &str,
        properties: &ViewData,
        component: Option<ResolvedComponent>,
        context: &mut RenderContext<'_>,
    ) -> ViewResult<String> {
        match component {
            Some(ResolvedComponent::Visible {
                output,
                data: component_data,
            }) => {
                let mut data = properties.clone();
                data.extend(component_data);
                match *output {
                    ComponentOutput::View(mut view) => {
                        data.extend(std::mem::take(&mut view.data));
                        view.data = data;
                        self.render_view_in_context(view, context)
                    }
                    ComponentOutput::InlineTemplate(source) => {
                        self.compiler().render_inline(name, &source, &data, context)
                    }
                }
            }
            Some(ResolvedComponent::Hidden) => Ok(String::new()),
            None => {
                let candidates = self.anonymous_component_candidates(name);
                let candidates: Vec<_> = candidates.iter().map(String::as_str).collect();
                let view = self.first(&candidates, properties.clone())?;
                self.render_view_in_context(view, context)
            }
        }
    }

    fn create(&self, name: Cow<'static, str>, data: ViewData) -> ViewResult<View> {
        let mut view = View {
            name,
            data,
            binding: Some(Box::new(ViewBinding {
                factory: self.clone(),
                file: None,
            })),
            created: false,
            creation_error: None,
            options: None,
        };
        self.call_creator(&mut view)?;
        Ok(view)
    }

    pub(super) fn call_creator(&self, view: &mut View) -> ViewResult<()> {
        if !view.created {
            self.view_source(view)?;
            self.call_events(view, |events| &events.creators)?;
            view.created = true;
        }
        Ok(())
    }

    fn call_events(
        &self,
        view: &mut View,
        select: impl FnOnce(&ViewEvents) -> &[(String, ViewCallback)],
    ) -> ViewResult<()> {
        let callbacks: Vec<_> = select(&self.events.read().unwrap())
            .iter()
            .filter(|(name, _)| matches_view(name, &view.name))
            .map(|(_, callback)| callback.clone())
            .collect();
        for callback in callbacks {
            callback(view)?;
        }
        Ok(())
    }

    pub fn render(&self, name: &str, data: &ViewData) -> ViewResult<String> {
        self.render_view(self.make(name.to_owned(), data.clone())?)
    }

    pub(crate) fn render_as(
        &self,
        name: &str,
        data: &ViewData,
        format: Format,
    ) -> ViewResult<String> {
        let mut context = RenderContext::new(Some(self));
        context.format = format;
        self.render_view_in_context(self.make(name.to_owned(), data.clone())?, &mut context)
    }

    pub fn render_view(&self, view: View) -> ViewResult<String> {
        self.render_view_in_context(view, &mut RenderContext::new(Some(self)))
    }

    pub(super) fn render_mail(&self, view: View, format: Format) -> ViewResult<String> {
        let mut context = RenderContext::new(Some(self));
        context.request = Default::default();
        context.mail = true;
        context.format = format;
        self.render_view_in_context(view, &mut context)
    }

    pub(crate) fn render_with_components(
        &self,
        name: &str,
        data: &ViewData,
        format: Format,
        render: &super::ComponentRenderer<'_>,
        escaped_echo: Option<&super::EscapedEcho<'_>>,
    ) -> ViewResult<String> {
        let mut context = RenderContext::new(Some(self));
        context.format = format;
        context.component_renderer = Some(render);
        context.escaped_echo = escaped_echo;
        self.render_view_in_context(self.make(name.to_owned(), data.clone())?, &mut context)
    }

    /// Renders a trusted inline Blade template using this application's views.
    pub fn render_inline(&self, source: &str, data: &ViewData) -> ViewResult<String> {
        self.compiler()
            .render_inline("", source, data, &mut RenderContext::new(Some(self)))
    }

    pub(super) fn render_in_request(
        &self,
        mut view: View,
        capture_local_json: bool,
    ) -> ViewResult<(String, super::RenderedView)> {
        let mut context = RenderContext::new(Some(self));
        let mut details = RenderedViewDetails::default();
        let html = self.render_view_ref(&mut view, &mut context, Some(&mut details))?;
        let mut data = self.get_shared();
        if let Some(errors) = super::middleware::shared_errors() {
            data.insert("errors".into(), errors);
        }
        let local_bindings = view.data.keys().cloned().collect();
        data.extend(view.data);
        let rendered = super::RenderedView {
            name: view.name.into_owned(),
            source_path: details.source_path,
            fragment: details.fragment,
            local_bindings,
            local_json: Default::default(),
            data,
        };
        if capture_local_json {
            rendered.local_json();
        }
        Ok((html, rendered))
    }

    pub(super) fn render_nested(
        &self,
        name: &str,
        data: &ViewData,
        context: &mut RenderContext<'_>,
    ) -> ViewResult<String> {
        self.render_view_in_context(self.make(name.to_owned(), data.clone())?, context)
    }

    pub(super) fn render_view_in_context(
        &self,
        mut view: View,
        context: &mut RenderContext<'_>,
    ) -> ViewResult<String> {
        self.render_view_ref(&mut view, context, None)
    }

    fn render_view_ref(
        &self,
        view: &mut View,
        context: &mut RenderContext<'_>,
        mut details: Option<&mut RenderedViewDetails>,
    ) -> ViewResult<String> {
        if let Some(error) = view.creation_error.take() {
            return Err(Arc::try_unwrap(error)
                .unwrap_or_else(|error| ViewError::RenderFailed(Box::new(error))));
        }
        let fragments = view.options.as_ref().and_then(|options| {
            context
                .gate_arguments
                .extend(options.gate_arguments.clone());
            context.iterations.extend(options.iterations.clone());
            options.fragments.clone()
        });
        match fragments {
            Some(FragmentSelection::Named(names)) => {
                self.call_creator(view)?;
                let mut html = String::new();
                let single = names.len() == 1;
                for name in names {
                    let mut render = context.fresh_tree();
                    let full = self.render_pass(
                        view,
                        &mut render,
                        Some(&name),
                        details
                            .as_deref_mut()
                            .map(|details| &mut details.source_path),
                    )?;
                    let fragment = render.fragment(&name);
                    if single
                        && fragment.is_some()
                        && let Some(details) = &mut details
                    {
                        details.fragment = Some(name);
                    }
                    html.push_str(&fragment.unwrap_or(full));
                }
                Ok(html)
            }
            Some(FragmentSelection::All) => {
                self.render_pass(
                    view,
                    context,
                    None,
                    details.map(|details| &mut details.source_path),
                )?;
                Ok(context.all_fragments())
            }
            None => self.render_pass(
                view,
                context,
                None,
                details.map(|details| &mut details.source_path),
            ),
        }
    }

    fn render_pass(
        &self,
        view: &mut View,
        context: &mut RenderContext<'_>,
        block: Option<&str>,
        source_path: Option<&mut PathBuf>,
    ) -> ViewResult<String> {
        self.call_creator(view)?;
        self.call_events(view, |events| &events.composers)?;
        let source = self.view_source(view)?;
        if let ResolvedSource::File(file) = &source {
            let engine = self
                .events
                .read()
                .unwrap()
                .engines
                .get(&file.extension)
                .cloned();
            if let Some(engine) = engine {
                if let Some(path) = source_path {
                    path.clone_from(&file.path);
                }
                return self.render_custom(engine.as_ref(), view, file, block, context);
            }
            #[cfg(feature = "minijinja")]
            if file.extension == "html" {
                if let Some(path) = source_path {
                    path.clone_from(&file.path);
                }
                return self.render_custom(self.minijinja.as_ref(), view, file, block, context);
            }
        }
        let mut data = if context.mail {
            self.events.read().unwrap().shared.clone()
        } else {
            self.get_shared()
        };
        if !context.mail
            && let Some(errors) = super::middleware::shared_errors()
        {
            data.insert("errors".into(), errors);
        }
        data.extend(
            view.data
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        );
        if let Some(path) = source_path {
            match &source {
                ResolvedSource::File(source) => path.clone_from(&source.path),
                ResolvedSource::Embedded { name, .. } => *path = Path::new("embedded").join(name),
            }
        }
        self.render_contents(source, &data, context)
    }

    fn render_custom(
        &self,
        engine: &dyn Engine,
        view: &View,
        file: &ViewFile,
        block: Option<&str>,
        context: &RenderContext<'_>,
    ) -> ViewResult<String> {
        let shared = json_data(&self.events.read().unwrap().shared.clone())?;
        let request = if context.mail {
            ViewData::new()
        } else {
            self.shared_data()
                .map_or_else(ViewData::new, |data| data.lock().unwrap().clone())
        };
        let mut request = json_data(&request)?;
        let session = if context.mail {
            None
        } else {
            context.request.template_session()
        };
        if !request.contains_key("form_errors")
            && let Some(forms) = session.as_ref().and_then(|session| session.get("errors"))
        {
            if !request.contains_key("errors")
                && let Some(errors) = forms.get("default")
            {
                request.insert("errors".into(), errors.clone());
            }
            request.insert("form_errors".into(), forms.clone());
        }
        let mut local = serde_json::Map::new();
        let mut markup = Vec::new();
        for (key, value) in &view.data {
            if let ViewValue::Instance(object) = value
                && let Some(html) = object.trusted_markup()
            {
                markup.push((key.clone(), super::Html::raw(html)));
            } else {
                local.insert(
                    key.clone(),
                    value
                        .to_json()
                        .map_err(|error| ViewError::RenderFailed(Box::new(error)))?,
                );
            }
        }
        static EMPTY_CONFIG: LazyLock<crate::config::Repository> =
            LazyLock::new(|| crate::config::Repository::new(Default::default()));
        let config = self
            .owner
            .upgrade()
            .map(|owner| owner.config())
            .transpose()?;
        let config = config.as_deref().unwrap_or(&*EMPTY_CONFIG);
        #[cfg(feature = "minijinja")]
        let (minijinja, finder_revision) = {
            let events = self.events.read().unwrap();
            let callbacks = events
                .package_minijinja
                .iter()
                .chain(&events.application_minijinja)
                .cloned()
                .collect::<Vec<_>>();
            (callbacks, self.finder.revision())
        };
        let template = Template {
            name: &view.name,
            file,
            layers: DataLayers {
                shared: &shared,
                request: &request,
                view: &local,
                markup: &markup,
            },
            block,
            finder: &self.finder,
            debug: self.finder.debug(),
            format: context.format,
            session: session.as_ref(),
            old_input: view
                .options
                .as_ref()
                .filter(|_| !context.mail)
                .and_then(|options| options.old_input.as_ref()),
            config,
            #[cfg(feature = "minijinja")]
            minijinja: &minijinja,
            #[cfg(feature = "minijinja")]
            finder_revision,
            #[cfg(feature = "minijinja")]
            direct_file: view
                .binding
                .as_ref()
                .is_some_and(|binding| binding.file.is_some()),
        };
        engine
            .render(&template)
            .map(super::Html::into_string)
            .map_err(|error| {
                super::ViewException::wrap(&file.path, ViewError::RenderFailed(error.into()))
            })
    }

    fn view_source(&self, view: &View) -> ViewResult<ResolvedSource<'_>> {
        if let Some(path) = view
            .binding
            .as_ref()
            .and_then(|binding| binding.file.as_deref())
        {
            self.finder.source_file(path).map(ResolvedSource::File)
        } else {
            self.source(&view.name)
        }
    }

    fn render_contents(
        &self,
        source: ResolvedSource<'_>,
        data: &ViewData,
        context: &mut RenderContext<'_>,
    ) -> ViewResult<String> {
        let source = match source {
            ResolvedSource::File(source) => source,
            ResolvedSource::Embedded { name, source } => {
                return self.compiler().render_with(
                    &Path::new("embedded").join(name),
                    source,
                    data,
                    context,
                );
            }
        };
        let engine = if source.extension == "blade.html" {
            "blade"
        } else {
            "file"
        };
        self.engines.resolve(engine)?.render(source, data, context)
    }

    pub fn get_finder(&self) -> &FileViewFinder {
        &self.finder
    }

    pub fn get_engine_resolver(&self) -> &EngineResolver {
        &self.engines
    }

    pub(crate) fn compiler_handle(&self) -> Arc<super::compilers::BladeCompiler> {
        self.engines.blade().compiler_handle()
    }

    pub(crate) fn compiler(&self) -> &BladeCompiler {
        self.engines.blade().get_compiler()
    }

    pub(super) fn cache_paths(&self) -> Vec<PathBuf> {
        self.finder.cache_paths()
    }

    pub(crate) fn render_error(
        &self,
        name: &str,
        status: u16,
        message: &str,
        exception: Option<ViewValue>,
    ) -> ViewResult<Option<String>> {
        if !self.exists(name) {
            return Ok(None);
        }
        let mut data = ViewData::from_iter([
            ("status".to_owned(), status.into()),
            ("message".to_owned(), message.into()),
            (
                "errors".to_owned(),
                crate::support::ViewErrorBag::new().into(),
            ),
        ]);
        if let Some(exception) = exception {
            data.insert("exception".to_owned(), exception);
        }
        self.render(name, &data).map(Some)
    }
}

impl ContractFactory for Factory {
    fn exists(&self, view: &str) -> bool {
        self.exists(view)
    }

    fn file(
        &self,
        path: &Path,
        data: ViewData,
        mut merge_data: ViewData,
    ) -> ViewResult<Box<dyn ContractView>> {
        if !matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("html" | "css")
        ) {
            return Err(ViewError::UnknownEngine);
        }
        merge_data.extend(data);
        let mut view = View {
            name: path
                .to_str()
                .ok_or(ViewError::InvalidName)?
                .to_owned()
                .into(),
            data: merge_data,
            binding: Some(Box::new(ViewBinding {
                factory: self.clone(),
                file: Some(path.to_owned()),
            })),
            created: false,
            creation_error: None,
            options: None,
        };
        self.call_creator(&mut view)?;
        Ok(Box::new(view))
    }

    fn make(
        &self,
        name: &str,
        data: ViewData,
        mut merge_data: ViewData,
    ) -> ViewResult<Box<dyn ContractView>> {
        merge_data.extend(data);
        let mut view = self.make(name.to_owned(), merge_data)?;
        view.binding = Some(Box::new(ViewBinding {
            factory: self.clone(),
            file: None,
        }));
        Ok(Box::new(view))
    }

    fn share(&self, key: &str, value: ViewValue) -> ViewValue {
        self.share(key, value.clone());
        value
    }

    fn composer(&self, views: &[&str], callback: Arc<ContractCallback>) {
        for &view in views {
            let callback = callback.clone();
            self.composer(view, move |view| callback(view));
        }
    }

    fn creator(&self, views: &[&str], callback: Arc<ContractCallback>) {
        for &view in views {
            let callback = callback.clone();
            self.creator(view, move |view| callback(view));
        }
    }

    fn add_namespace(&self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        self.finder.append_hints(namespace, hints)
    }

    fn replace_namespace(&self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        self.finder.replace_hints(namespace, hints)
    }
}

impl ContractView for View {
    fn name(&self) -> &str {
        self.name()
    }

    fn with(&mut self, key: &str, value: ViewValue) -> &mut dyn ContractView {
        self.data_mut().insert(key.to_owned(), value);
        self
    }

    fn get_data(&self) -> &ViewData {
        self.data()
    }

    fn render(&mut self) -> ViewResult<String> {
        use crate::support::facades::{Facade as _, View as ViewFacade};
        let factory = match &self.binding {
            Some(binding) => binding.factory.clone(),
            None => ViewFacade::get_facade_root()?.as_ref().clone(),
        };
        factory.render_view_ref(self, &mut RenderContext::new(Some(&factory)), None)
    }
}

#[derive(Default)]
struct RenderedViewDetails {
    source_path: PathBuf,
    fragment: Option<String>,
}

pub(super) fn is_blade_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".blade.html"))
}

fn json_data(data: &ViewData) -> ViewResult<serde_json::Map<String, serde_json::Value>> {
    data.iter()
        .map(|(key, value)| value.to_json().map(|value| (key.clone(), value)))
        .collect::<Result<_, _>>()
        .map_err(|error| ViewError::RenderFailed(Box::new(error)))
}

fn matches_view(pattern: &str, name: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    let Some(name) = name.strip_prefix(prefix) else {
        return false;
    };
    let Some((middle, suffix)) = rest.rsplit_once('*') else {
        return name.ends_with(rest);
    };
    let Some(name) = name.strip_suffix(suffix) else {
        return false;
    };
    middle
        .split('*')
        .try_fold(name, |remaining, part| {
            remaining.split_once(part).map(|(_, tail)| tail)
        })
        .is_some()
}
