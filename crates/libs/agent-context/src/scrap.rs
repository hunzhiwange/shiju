pub const FOO: &str = "42";

pub const BAR: i32 = 123;

pub fn dummy_function() {
    println!("This is a dummy function");
}

pub fn random_helper() -> bool {
    let now = web_time::SystemTime::now();

    let duration = now.duration_since(web_time::SystemTime::UNIX_EPOCH);

    let nanos = duration.unwrap_or_default().as_nanos();

    nanos.is_multiple_of(2)
}
