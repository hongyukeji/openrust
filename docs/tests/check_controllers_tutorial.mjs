import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {serve} from 'vitepress';

const require=createRequire(import.meta.url);
const {chromium}=require(process.env.DOCS_PLAYWRIGHT_MODULE);
const root=process.env.ARTISAN_DOCS_ROOT || fileURLToPath(new URL('../',import.meta.url));
const browser=await chromium.launch({executablePath:process.env.DOCS_BROWSER_PATH});
try {
    for (const base of ['/','/docs/']) {
        const {server}=await serve({root,base,port:0});
        try {
            for (const locale of ['en','zh-Hans','zh-Hant']) {
                for (const width of [375,1440]) {
                    const page=await browser.newPage({viewport:{width,height:900}});
                    const errors=[];
                    page.on('pageerror',error=>errors.push(error.message));
                    const response=await page.goto(
                        `http://127.0.0.1:${server.address().port}${base}${locale}/the-basics/controllers.html#generating-form-requests`
                    );
                    assert.equal(response.status(),200);
                    const model=page.locator('#specifying-the-resource-model');
                    const requests=page.locator('#generating-form-requests');
                    assert.equal(await model.count(),1);
                    assert.equal(await requests.count(),1);
                    await requests.scrollIntoViewIfNeeded();
                    const text=await page.locator('.vp-doc').innerText();
                    const introduction=page.locator('#introduction + p');
                    assert.equal(await introduction.count(),1);
                    assert((await introduction.innerText()).includes('app/http/controllers'));
                    assert(text.includes('make:controller PhotoController --model=Photo --resource'));
                    assert(text.includes('StorePhotoRequest'));
                    assert(text.includes('UpdatePhotoRequest'));
                    assert(text.includes('ResourceController::action_with_form_request'));
                    assert.equal(await page.locator('#customizing-missing-model-behavior').count(),1);
                    assert.equal(await page.locator('#soft-deleted-models').count(),1);
                    assert(text.includes('controller.missing(missing_item)'));
                    assert(text.includes('with_trashed_for'));
                    assert.equal(await page.locator('#api-resource-routes').count(),1);
                    for (const method of ['resources', 'api_resources', 'soft_deletable_resources']) {
                        assert(text.includes(`Route::${method}([`));
                    }
                    assert.equal(await page.locator('#middleware-and-resource-controllers').count(),1);
                    for (const method of ['middleware_for', 'without_middleware_for']) {
                        assert(text.includes(`.${method}(`));
                    }
                    assert.equal(await page.locator('#controller-middleware').count(),1);
                    assert.equal(await page.locator('#middleware-attributes').count(),1);
                    assert.equal(await page.locator('#authorization-attributes').count(),1);
                    assert(text.includes('#[controller(base = BaseController)]'));
                    assert(text.includes('#[authorize("create", PolicyTarget::of::<Comment>(), "post")]'));
                    assert(text.includes('impl HasMiddleware for PhotosController'));
                    assert(text.includes('.with_middleware("index")'));
                    assert.equal(await page.locator('#scoping-nested-resources').count(),1);
                    assert.equal(await page.locator('#restful-scoping-resource-routes').count(),1);
                    assert(text.includes('controller.scoped(&[])'));
                    assert(text.includes('NamedRelations'));
                    assert(text.includes('{post:slug}'));
                    for (const anchor of [
                        'restful-partial-resource-routes', 'restful-nested-resources', 'shallow-nesting',
                        'restful-naming-resource-routes', 'restful-naming-resource-route-parameters',
                        'restful-supplementing-resource-controllers',
                    ]) {
                        assert.equal(await page.locator(`#${anchor}`).count(),1);
                    }
                    assert(text.includes('.parameter("users", "operator")'));
                    assert(text.includes('Route::singletons'));
                    assert(text.includes('Route::api_singletons'));
                    for (const anchor of [
                        'singleton-resource-controllers', 'creatable-singleton-resources', 'api-singleton-resources',
                    ]) {
                        assert.equal(await page.locator(`#${anchor}`).count(),1);
                    }
                    for (const example of [
                        'Route::singleton("profile", controller)',
                        'Route::singleton("albums.thumbnail", controller.creatable())',
                        'Route::singleton("avatar", controller.destroyable())',
                        'Route::api_singleton("api/profile", controller)',
                        'Route::api_singleton("api/albums.thumbnail", controller.creatable())',
                    ]) {
                        assert(text.includes(example));
                    }
                    assert.equal(await page.locator('#restful-localizing-resource-uris').count(),1);
                    assert(text.includes('Route::set_resource_verbs'));
                    assert(text.includes('Route::resource_verbs'));
                    assert.equal(await page.locator('#constructor-injection').count(),1);
                    assert.equal(await page.locator('#writing-controllers').count(),1);
                    assert.equal(await page.locator('#basic-controllers').count(),1);
                    assert.equal(await page.locator('#method-injection').count(),1);
                    assert(text.includes('ControllerDispatcher::with_dependency'));
                    assert(text.includes('ControllerDispatcher::with_dependencies(TeamController::update)'));
                    assert(text.includes('ResourceController::action_with_dependencies'));
                    assert.equal(await page.locator('#single-action-controllers').count(),1);
                    assert(text.includes('make:controller ProvisionServer --invokable'));
                    assert(text.includes('ControllerDispatcher::<ProvisionServer>::invokable()'));
                    assert.deepEqual(errors,[]);
                    console.log(`${base} ${locale} ${width}: controller generation PASS`);
                    await page.close();
                }
            }
        } finally {await new Promise((resolve,reject)=>server.close(error=>error?reject(error):resolve()));}
    }
} finally {await browser.close();}
