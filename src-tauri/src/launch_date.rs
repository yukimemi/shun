use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, Utc};
use teravars::{Engine, Kwargs, State, TeraError, TeraResult, Value};

pub(crate) fn engine_at(now: DateTime<FixedOffset>) -> Engine {
    let mut engine = Engine::new();
    engine.register_function("now", move |args: Kwargs, _: &State| -> TeraResult<Value> {
        check_options(&args, &["utc", "timestamp"])?;
        let utc = args.get::<bool>("utc")?.unwrap_or(false);
        if args.get::<bool>("timestamp")?.unwrap_or(false) {
            Ok(Value::from(now.timestamp()))
        } else if utc {
            Ok(Value::from(now.with_timezone(&Utc).to_rfc3339()))
        } else {
            Ok(Value::from(now.to_rfc3339()))
        }
    });
    engine.tera_mut().register_filter("date", date);
    engine
}

pub(crate) fn engine() -> Engine {
    engine_at(Local::now().fixed_offset())
}

fn check_options(args: &Kwargs, allowed: &[&str]) -> TeraResult<()> {
    for (key, _) in args.iter() {
        if !allowed.iter().any(|name| key.as_str() == Some(*name)) {
            return Err(TeraError::message(format!(
                "Unsupported date/time option: {key:?}"
            )));
        }
    }
    Ok(())
}

fn date(value: Value, args: Kwargs, _: &State) -> TeraResult<String> {
    check_options(&args, &["format"])?;
    let format = args.get::<&str>("format")?.unwrap_or("%Y-%m-%d");
    let invalid = || TeraError::message(format!("Invalid date format `{format}`"));
    if chrono::format::StrftimeItems::new(format)
        .any(|item| matches!(item, chrono::format::Item::Error))
    {
        return Err(invalid());
    }
    let datetime = if let Some(seconds) = value.as_i64() {
        DateTime::from_timestamp(seconds, 0).map(|d| d.fixed_offset())
    } else if let Some(text) = value.as_str() {
        text.parse::<DateTime<FixedOffset>>().ok().or_else(|| {
            text.parse::<NaiveDateTime>()
                .ok()
                .or_else(|| {
                    NaiveDate::parse_from_str(text, "%Y-%m-%d")
                        .ok()?
                        .and_hms_opt(0, 0, 0)
                })
                .map(|d| d.and_utc().fixed_offset())
        })
    } else {
        None
    }
    .ok_or_else(|| {
        TeraError::message("date expects an RFC3339 date, YYYY-MM-DD date or integer timestamp")
    })?;
    use std::fmt::Write;
    let mut out = String::new();
    write!(&mut out, "{}", datetime.format(format)).map_err(|_| invalid())?;
    Ok(out)
}
