use openrust::{
    database::{DatabaseResult, seeder, seeder::SeederEntry},
    model::create,
};

use crate::app::models::User;

include!(concat!(env!("OUT_DIR"), "/seeders.rs"));

#[seeder(default, without_events)]
pub(crate) async fn database() -> DatabaseResult<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;
    Ok(())
}

// 入口保留在正式源码中，生成文件只提供自动发现的模块和清单数据。
pub(crate) const fn entries() -> &'static [SeederEntry] {
    include!(concat!(env!("OUT_DIR"), "/seeder_entries.rs"))
}
