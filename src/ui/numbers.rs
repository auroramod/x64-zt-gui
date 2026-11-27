const THOUSAND: usize = 1_000;
const MILLION: usize = 1_000_000;

pub fn full_count(count: usize) -> String {
    let digits = count.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

pub fn compact_count(count: usize) -> String {
    match count {
        0..THOUSAND => count.to_string(),
        THOUSAND..MILLION => scaled(count, THOUSAND, "K"),
        _ => scaled(count, MILLION, "M"),
    }
}

fn scaled(count: usize, unit: usize, suffix: &str) -> String {
    let tenths = count * 10 / unit;
    if tenths >= 100 || tenths.is_multiple_of(10) {
        format!("{}{suffix}", tenths / 10)
    } else {
        format!("{}.{}{suffix}", tenths / 10, tenths % 10)
    }
}
