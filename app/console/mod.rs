mod commands;

use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(#[allow(unused_variables)] schedule: &mut Schedule) {
    // schedule.command("inspire").hourly();
}
