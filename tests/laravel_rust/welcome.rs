use openrust::inertia::{self, Page, props};

pub async fn show() -> Page {
    inertia::render("Welcome", props! { laravelVersion => openrust::VERSION })
}
