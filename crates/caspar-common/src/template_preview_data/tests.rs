//! Ported from `tools/test-templatepreview.cpp`, check for check, with its
//! wording. The strings are checked the way a template reads them: JSON has
//! to parse back to the fields, XML has to carry each field with its value
//! encoded, and the JavaScript literal has to survive quotes, backslashes and
//! line breaks.

use super::*;
use crate::qt_json::JsonValue;

fn fields() -> Vec<(String, String)> {
    vec![
        ("f0".into(), "S\u{e9}ville & \"Co\"".into()),
        ("f1".into(), "line one\nline two".into()),
        ("label".into(), "<b>Keynote</b>".into()),
    ]
}

fn object(json: &str) -> JsonObject {
    match qt_json::parse(json.as_bytes()) {
        Ok(Json::Object(o)) => o,
        _ => JsonObject::new(),
    }
}

#[test]
fn json() {
    let json = data_string(&fields(), true, false, 1);
    let parsed = object(&json);
    assert!(
        !parsed.is_empty(),
        "the JSON string parses as an object, as a template's JSON.parse will"
    );
    assert!(
        parsed.get("f0").str() == "S\u{e9}ville & \"Co\"",
        "a value with quotes and accents comes back exactly"
    );
    assert!(
        parsed.get("f1").str() == "line one\nline two",
        "and one with a line break"
    );
    assert!(
        !json.contains("\\\"Co\\\\\""),
        "without the extra escaping AMCP adds on air"
    );
    assert!(
        object(&data_string(&fields(), true, true, 1))
            .get("label")
            .str()
            == "<B>KEYNOTE</B>",
        "uppercase data is uppercased, as on air"
    );
}

#[test]
fn xml() {
    let xml = data_string(&fields(), false, false, 1);
    assert!(
        xml.starts_with("<templateData>") && xml.ends_with("</templateData>"),
        "XML is a templateData document"
    );
    assert!(
        xml.contains("<componentData id=\"f0\"><data id=\"text\" value=\"S\u{e9}ville &amp; &quot;Co&quot;\"/></componentData>"),
        "each field is a componentData with its value encoded, in plain quotes"
    );
    assert!(
        xml.contains("value=\"line one&#10;line two\""),
        "keeping line breaks encodes them"
    );
    assert!(
        data_string(&fields(), false, false, 0).contains("value=\"line oneline two\""),
        "stripping line breaks removes them"
    );
    assert!(
        data_string(&fields(), false, false, 2).contains("value=\"line one&lt;br&gt;line two\""),
        "innerHTML turns them into an encoded <br>"
    );
    assert!(!xml.contains("\\\""), "no AMCP escaping");
    assert!(
        data_string(&[], false, false, 1) == "<templateData></templateData>",
        "no fields is an empty document"
    );
}

#[test]
fn sample_data() {
    assert!(
        object(&debug_data_as_json(
            "{ \"hours\": \"0\", \"minutes\": \"15\" }"
        ))
        .get("minutes")
        .str()
            == "15",
        "a double-quoted debugData object becomes a JSON string"
    );
    assert!(
        object(&debug_data_as_json("{ 'f0': 'Name', 'f1': 'Title' }"))
            .get("f1")
            .str()
            == "Title",
        "a single-quoted one too"
    );
    assert!(
        debug_data_as_json("{ f0: someVariable }").is_empty(),
        "something that is not data is nothing"
    );
}

#[test]
fn javascript() {
    let nasty = "a \"quote\", a 'quote', a \\backslash\\, a\nbreak, </script> and \u{2028}";
    let literal = js_string(nasty);
    assert!(
        literal.starts_with('"') && literal.ends_with('"'),
        "a literal is quoted"
    );
    assert!(
        !literal.contains('\n') && !literal.contains('\u{2028}'),
        "with no raw line break or line separator inside"
    );
    let back = match qt_json::parse(format!("[{literal}]").as_bytes()) {
        Ok(Json::Array(a)) => a[0].str().to_string(),
        _ => String::new(),
    };
    assert!(back == nasty, "and it reads back to exactly the string");
}

#[test]
fn fitting_the_page() {
    let f = fit(480, 270, 1920, 1080);
    assert!(
        (f.scale - 0.25).abs() < 1e-9 && f.x == 0.0 && f.y == 0.0,
        "a 16:9 panel shows the whole frame at a quarter"
    );
    let f = fit(480, 400, 1920, 1080);
    assert!(
        (f.scale - 0.25).abs() < 1e-9 && f.x == 0.0 && (f.y - 65.0).abs() < 1e-9,
        "a tall panel letterboxes, centred"
    );
    let f = fit(300, 270, 1920, 1080);
    assert!(
        (f.scale - 0.15625).abs() < 1e-9 && f.x.abs() < 1e-9,
        "a narrow panel scales below the view's 25 % zoom limit"
    );
    let f = fit(0, 270, 1920, 1080);
    assert!(
        f.scale == 1.0,
        "a panel with no size yet leaves the page alone"
    );
    let script = fit_script(&fit(480, 400, 1920, 1080), 1920, 1080);
    assert!(
        script.contains("width: 1920px; height: 1080px")
            && script.contains("translate(0.00px, 65.00px) scale(0.25000)"),
        "the script lays the page out at its design size and scales it into place"
    );
}
