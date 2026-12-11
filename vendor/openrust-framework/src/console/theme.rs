use std::time::Duration;

/// 格式化人读耗时，按显示精度舍入后选择毫秒、秒或更大的单位。
pub fn elapsed(duration: Duration) -> String {
    let nanos = duration.as_nanos();
    let tenths_of_millis = (nanos + 50_000) / 100_000;
    if tenths_of_millis < 10_000 {
        return format!("{}.{:01}ms", tenths_of_millis / 10, tenths_of_millis % 10);
    }
    let hundredths_of_seconds = (nanos + 5_000_000) / 10_000_000;
    if hundredths_of_seconds < 6_000 {
        return format!(
            "{}.{:02}s",
            hundredths_of_seconds / 100,
            hundredths_of_seconds % 100
        );
    }

    let seconds = duration.as_secs().max(60);
    let units = [
        (seconds / 86_400, "d"),
        (seconds / 3_600 % 24, "h"),
        (seconds / 60 % 60, "m"),
        (seconds % 60, "s"),
    ];
    let largest = units[..3]
        .iter()
        .position(|(count, _)| *count != 0)
        .expect("耗时至少为一分钟");
    let (count, unit) = units[largest];
    let (next_count, next_unit) = units[largest + 1];
    if next_count == 0 {
        format!("{count}{unit}")
    } else {
        format!("{count}{unit} {next_count}{next_unit}")
    }
}
