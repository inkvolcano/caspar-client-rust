//! Ported from `tools/test-ograf.cpp`, check for check, with its wording.
//!
//! The parsing holds two lines at once - be liberal about what a valid
//! manifest may contain, and refuse anything that could reach outside the
//! graphic's own folder. The l3rd-name manifest is the real one from the EBU's
//! own examples.

use super::*;

/// The EBU's own l3rd-name example, trimmed to the fields that carry meaning.
const REAL_EXAMPLE: &[u8] = br#"{
        "$schema": "https://ograf.ebu.io/v1/specification/json-schemas/graphics/schema.json",
        "name": "Lower 3rd - Name",
        "description": "Name lower third",
        "id": "l3rd-name",
        "main": "graphic.mjs",
        "thumbnails": [ { "file": "thumbnail.webp" } ],
        "version": "0",
        "customActions": [
            { "id": "highlight", "name": "Highlight", "schema": null }
        ],
        "supportsRealTime": true,
        "supportsNonRealTime": true,
        "schema": {
            "type": "object",
            "properties": {
                "name":  { "type": "string", "title": "Name",  "default": "John Doe" },
                "title": { "type": "string", "title": "Title", "default": "OGraf expert" }
            }
        }
    }"#;

fn defaults(json: &[u8]) -> JsonObject {
    default_data_for(&parse(json).schema)
}

fn field_named(fields: &[Field], key: &str) -> Field {
    fields
        .iter()
        .find(|f| f.key == key)
        .cloned()
        .unwrap_or_default()
}

fn fields_from_schema(json: &str) -> Vec<Field> {
    fields_for(&parse(json.as_bytes()).schema, "")
}

#[test]
fn a_real_manifest_reads_correctly() {
    let manifest = parse(REAL_EXAMPLE);
    assert!(manifest.valid, "the EBU's own example parses");
    assert_eq!(manifest.id, "l3rd-name", "the id is read");
    assert_eq!(manifest.name, "Lower 3rd - Name", "the name is read");
    assert_eq!(manifest.main, "graphic.mjs", "the module to load is read");
    assert_eq!(manifest.version, "0", "the version is read");
    assert!(manifest.supports_real_time, "real-time support is read");
    assert!(
        manifest.supports_non_real_time,
        "non-real-time support is read"
    );
    assert_eq!(
        manifest.custom_actions.len(),
        1,
        "the custom action is found"
    );
    assert_eq!(manifest.custom_actions[0].id, "highlight", "its id is read");
    assert_eq!(
        manifest.custom_actions[0].name, "Highlight",
        "its name is read"
    );
    assert_eq!(manifest.thumbnails.len(), 1, "the thumbnail is found");
    assert_eq!(
        manifest.step_count, 1,
        "an undeclared stepCount defaults to one"
    );
}

#[test]
fn defaults_come_out_of_the_schema() {
    let data = defaults(REAL_EXAMPLE);
    assert_eq!(
        data.get("name").str(),
        "John Doe",
        "a default is taken from the schema"
    );
    assert_eq!(
        data.get("title").str(),
        "OGraf expert",
        "and so is the next one"
    );
    assert_eq!(data.len(), 2, "and nothing else is invented");
}

#[test]
fn an_undefaulted_field_is_left_alone() {
    let data = defaults(
        br#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "withDefault": { "type": "string", "default": "yes" },
            "without":     { "type": "string" }
        } }
    }"#,
    );
    assert!(
        data.contains("withDefault"),
        "the defaulted field is present"
    );
    assert!(
        !data.contains("without"),
        "the undefaulted field is absent, not empty"
    );
    assert_eq!(data.len(), 1, "exactly one field was produced");
}

#[test]
fn every_type_of_default_survives() {
    let data = defaults(
        br#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "text":   { "type": "string",  "default": "hello" },
            "count":  { "type": "integer", "default": 7 },
            "ratio":  { "type": "number",  "default": 1.5 },
            "onAir":  { "type": "boolean", "default": true },
            "tags":   { "type": "array",   "default": ["a","b"] },
            "blank":  { "type": "string",  "default": "" },
            "zero":   { "type": "integer", "default": 0 },
            "off":    { "type": "boolean", "default": false }
        } }
    }"#,
    );
    assert_eq!(data.get("text").str(), "hello", "a string default survives");
    assert_eq!(
        data.get("count").int_or(0),
        7,
        "an integer default survives"
    );
    assert!(
        data.get("ratio").double() == 1.5,
        "a number default survives"
    );
    assert!(
        data.get("onAir").bool_or(false),
        "a boolean default survives"
    );
    assert!(
        data.get("tags").array().is_some(),
        "an array default survives"
    );
    assert!(data.contains("blank"), "an empty-string default is kept");
    assert!(data.contains("zero"), "a zero default is kept");
    assert!(data.contains("off"), "a false default is kept");
    assert_eq!(data.len(), 8, "all eight are present");
}

#[test]
fn nested_objects_are_walked() {
    let data = defaults(
        br#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "home": { "type": "object", "properties": {
                "name":  { "type": "string", "default": "Rovers" },
                "score": { "type": "integer", "default": 0 }
            } },
            "empty": { "type": "object", "properties": {
                "nothing": { "type": "string" }
            } }
        } }
    }"#,
    );
    assert!(
        data.get("home").object().is_some(),
        "a nested object is produced"
    );
    assert_eq!(
        data.get("home").object().unwrap().get("name").str(),
        "Rovers",
        "its defaults are inside it"
    );
    assert!(
        data.get("home").object().unwrap().contains("score"),
        "including a zero"
    );
    assert!(
        !data.contains("empty"),
        "an object with no defaults inside is not produced at all"
    );
}

#[test]
fn nothing_can_climb_out_of_the_graphics_folder() {
    let nasty: [&str; 5] = [
        r#"{"id":"x","main":"../../../windows/system32/evil.js"}"#,
        r#"{"id":"x","main":"/etc/passwd"}"#,
        r#"{"id":"x","main":"C:/windows/evil.js"}"#,
        r#"{"id":"x","main":"\\server\share\evil.js"}"#,
        r#"{"id":"x","main":"sub/../../out.mjs"}"#,
    ];
    for json in nasty {
        let manifest = parse(json.as_bytes());
        let shown: String = json.chars().take(60).collect();
        assert!(!manifest.valid, "refused: {shown}");
        assert!(!manifest.error.is_empty(), "and said why");
    }
    assert!(
        !parse(br#"{"id":"a/b","main":"g.mjs"}"#).valid,
        "an id with a slash is refused"
    );
    assert!(
        parse(br#"{"id":"a-b_c.1","main":"g.mjs"}"#).valid,
        "an ordinary id is accepted"
    );
}

#[test]
fn an_incomplete_manifest_says_what_is_missing() {
    let no_id = parse(br#"{"main":"g.mjs"}"#);
    assert!(!no_id.valid, "a manifest with no id is refused");
    assert!(no_id.error.contains("id"), "and the message names the id");

    let no_main = parse(br#"{"id":"x"}"#);
    assert!(!no_main.valid, "a manifest with no main is refused");
    assert!(no_main.error.contains("main"), "and the message names main");

    let broken = parse(b"{ this is not json");
    assert!(!broken.valid, "unparseable JSON is refused");
    assert!(
        !broken.error.is_empty(),
        "and says so rather than looking empty"
    );

    let not_an_object = parse(b"[1,2,3]");
    assert!(!not_an_object.valid, "a JSON array is not a manifest");

    let no_name = parse(br#"{"id":"my-graphic","main":"g.mjs"}"#);
    assert!(no_name.valid, "a manifest with no name is still valid");
    assert_eq!(
        no_name.name, "my-graphic",
        "and falls back to the id as its label"
    );
}

#[test]
fn step_count_is_read_or_defaulted() {
    assert_eq!(
        parse(br#"{"id":"x","main":"g.mjs","stepCount":3}"#).step_count,
        3,
        "a declared stepCount is read"
    );
    assert_eq!(
        parse(br#"{"id":"x","main":"g.mjs"}"#).step_count,
        1,
        "an absent stepCount is one"
    );
    assert_eq!(
        parse(br#"{"id":"x","main":"g.mjs","stepCount":-1}"#).step_count,
        -1,
        "-1 means dynamic and is preserved"
    );
    assert_eq!(
        parse(br#"{"id":"x","main":"g.mjs","stepCount":"lots"}"#).step_count,
        1,
        "a stepCount that is not a number falls back to one"
    );
}

#[test]
fn manifest_files_are_recognised_by_name() {
    assert!(
        is_manifest_file_name("l3rd.ograf.json"),
        "an ordinary manifest is recognised"
    );
    assert!(
        is_manifest_file_name("My Graphic.OGRAF.JSON"),
        "case does not matter"
    );
    assert!(
        !is_manifest_file_name("graphic.json"),
        "a plain .json is not a manifest"
    );
    assert!(
        !is_manifest_file_name(".ograf.json"),
        "a bare suffix with no name is not a manifest"
    );
    assert!(
        !is_manifest_file_name("ograf.json"),
        "and neither is the suffix without the dot"
    );
    assert!(
        !is_manifest_file_name("l3rd.ograf.json.bak"),
        "nor a backup of one"
    );
}

#[test]
fn vendor_extensions_are_ignored_rather_than_rejected() {
    let manifest =
        parse(br#"{"id":"x","main":"g.mjs","v_someVendor":{"anything":true},"unknownField":42}"#);
    assert!(
        manifest.valid,
        "a manifest with vendor extensions still loads"
    );
    assert_eq!(manifest.id, "x", "and its own fields are unaffected");
}

#[test]
fn every_gdd_type_reaches_the_right_editor() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "headline":  { "type": "string",  "gddType": "single-line" },
            "body":      { "type": "string",  "gddType": "multi-line" },
            "logo":      { "type": "string",  "gddType": "file-path/image-path" },
            "tint":      { "type": "string",  "gddType": "color-rrggbb" },
            "tintAlpha": { "type": "string",  "gddType": "color-rrggbbaa" },
            "score":     { "type": "integer" },
            "holdMs":    { "type": "number",  "gddType": "duration-ms" },
            "opacity":   { "type": "number",  "gddType": "percentage" },
            "ratio":     { "type": "number" },
            "onAir":     { "type": "boolean" },
            "align":     { "type": "string",  "gddType": "select", "enum": ["left","center","right"] }
        } }
    }"#,
    );
    assert_eq!(fields.len(), 11, "every property became a field");
    let m = |key: &str| field_named(&fields, key).mode;
    assert_eq!(m("headline"), mode::TEXT, "a single-line string is text");
    assert_eq!(m("body"), mode::TEXT, "a multi-line string is text");
    assert_eq!(m("logo"), mode::TEXT, "a file path is text");
    assert_eq!(m("tint"), mode::COLOR, "color-rrggbb is a colour");
    assert_eq!(m("tintAlpha"), mode::COLOR, "color-rrggbbaa is a colour");
    assert_eq!(m("score"), mode::INTEGER, "an integer is an integer");
    assert_eq!(m("holdMs"), mode::INTEGER, "duration-ms is an integer");
    assert_eq!(m("opacity"), mode::DECIMAL, "a percentage is a decimal");
    assert_eq!(m("ratio"), mode::DECIMAL, "a number is a decimal");
    assert_eq!(m("onAir"), mode::BOOLEAN, "a boolean is a boolean");
    assert_eq!(m("align"), mode::CYCLE, "a select is a cycle");
    assert_eq!(
        field_named(&fields, "align").cycle_values,
        "left|center|right",
        "and its choices are carried in the order the schema lists them"
    );
}

#[test]
fn an_enum_is_a_choice_even_without_gdd() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "side": { "type": "string", "enum": ["home","away"] }
        } }
    }"#,
    );
    assert_eq!(
        field_named(&fields, "side").mode,
        mode::CYCLE,
        "a bare enum is a cycle"
    );
    assert_eq!(
        field_named(&fields, "side").cycle_values,
        "home|away",
        "with its choices"
    );
}

#[test]
fn numeric_choices_survive_as_choices() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "period": { "type": "integer", "gddType": "select", "enum": [1, 2, 3] }
        } }
    }"#,
    );
    assert_eq!(
        field_named(&fields, "period").mode,
        mode::CYCLE,
        "a numeric select is still a cycle"
    );
    assert_eq!(
        field_named(&fields, "period").cycle_values,
        "1|2|3",
        "and its numbers are rendered plainly"
    );
}

#[test]
fn a_choice_containing_a_pipe_is_dropped_rather_than_splitting() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "layout": { "type": "string", "enum": ["a|b", "c", "d"] }
        } }
    }"#,
    );
    assert_eq!(
        field_named(&fields, "layout").cycle_values,
        "c|d",
        "the pipe-carrying choice is dropped"
    );
}

#[test]
fn defaults_are_rendered_for_a_text_table() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "name":    { "type": "string",  "default": "John Doe" },
            "onAir":   { "type": "boolean", "default": true },
            "offAir":  { "type": "boolean", "default": false },
            "score":   { "type": "integer", "default": 3 },
            "ratio":   { "type": "number",  "default": 1.5 },
            "whole":   { "type": "number",  "default": 2 },
            "zero":    { "type": "integer", "default": 0 },
            "blank":   { "type": "string",  "default": "" },
            "none":    { "type": "string" }
        } }
    }"#,
    );
    let f = |key: &str| field_named(&fields, key);
    assert_eq!(f("name").value, "John Doe", "a string default is itself");
    assert_eq!(f("onAir").value, "true", "a true default renders as true");
    assert_eq!(
        f("offAir").value,
        "false",
        "a false default renders as false"
    );
    assert_eq!(f("score").value, "3", "an integer renders plainly");
    assert_eq!(f("ratio").value, "1.5", "a fraction keeps its point");
    assert_eq!(
        f("whole").value,
        "2",
        "a whole number loses its decimal point"
    );
    assert!(f("zero").has_default, "a zero default counts as a default");
    assert_eq!(f("zero").value, "0", "and renders as zero");
    assert!(
        f("blank").has_default,
        "an empty-string default counts as a default"
    );
    assert_eq!(f("blank").value, "", "and renders as empty");
    assert!(!f("none").has_default, "a field with no default says so");
    assert_eq!(f("none").value, "", "and carries nothing");
}

#[test]
fn titles_become_labels_and_keys_are_the_fallback() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "f0":   { "type": "string", "title": "Presenter name" },
            "bare": { "type": "string" }
        } }
    }"#,
    );
    assert_eq!(
        field_named(&fields, "f0").label,
        "Presenter name",
        "a title becomes the label"
    );
    assert_eq!(
        field_named(&fields, "bare").label,
        "bare",
        "and the key stands in when there is none"
    );
}

#[test]
fn nested_objects_flatten_onto_rows() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "home": { "type": "object", "properties": {
                "name":  { "type": "string",  "default": "Rovers" },
                "score": { "type": "integer", "default": 0 }
            } },
            "clock": { "type": "string", "default": "00:00" }
        } }
    }"#,
    );
    assert_eq!(fields.len(), 3, "the group became rows, not a single row");
    assert_eq!(
        field_named(&fields, "home.name").value,
        "Rovers",
        "a nested field keeps its default"
    );
    assert_eq!(
        field_named(&fields, "home.score").mode,
        mode::INTEGER,
        "and its type"
    );
    assert_eq!(
        field_named(&fields, "home.name").label,
        "name",
        "its label is the leaf, not the path"
    );
    assert_eq!(
        field_named(&fields, "clock").value,
        "00:00",
        "a sibling at the top level is unaffected"
    );
}

#[test]
fn an_object_with_no_properties_is_still_a_row() {
    let fields = fields_from_schema(
        r#"{
        "id": "x", "main": "g.mjs",
        "schema": { "type": "object", "properties": {
            "extras": { "type": "object" }
        } }
    }"#,
    );
    assert_eq!(fields.len(), 1, "the opaque object still produced a field");
    assert_eq!(
        field_named(&fields, "extras").key,
        "extras",
        "under its own name"
    );
}

#[test]
fn a_schema_with_nothing_in_it_produces_nothing() {
    assert_eq!(
        fields_from_schema(r#"{"id":"x","main":"g.mjs"}"#).len(),
        0,
        "a manifest with no schema has no fields"
    );
    assert_eq!(
        fields_from_schema(r#"{"id":"x","main":"g.mjs","schema":{"type":"object"}}"#).len(),
        0,
        "a schema with no properties has no fields"
    );
    assert_eq!(
        fields_from_schema(
            r#"{"id":"x","main":"g.mjs","schema":{"type":"object","properties":{}}}"#
        )
        .len(),
        0,
        "an empty properties object has no fields"
    );
}

#[test]
fn the_real_example_produces_the_right_two_rows() {
    let fields = fields_for(&parse(REAL_EXAMPLE).schema, "");
    assert_eq!(fields.len(), 2, "the EBU example has two editable fields");
    assert_eq!(
        field_named(&fields, "name").value,
        "John Doe",
        "the name default"
    );
    assert_eq!(field_named(&fields, "name").label, "Name", "and its title");
    assert_eq!(
        field_named(&fields, "title").value,
        "OGraf expert",
        "the title default"
    );
    assert_eq!(
        field_named(&fields, "name").mode,
        mode::TEXT,
        "both are plain text"
    );
}

#[test]
fn the_parse_error_carries_qts_wording() {
    assert_eq!(
        parse(b"{ this is not json").error,
        "The manifest is not valid JSON: unterminated object"
    );
    assert_eq!(
        parse(b"[1,2,3]").error,
        "The manifest is not a JSON object."
    );
}

#[test]
fn a_manifest_is_found_on_disk() {
    let root = std::env::temp_dir().join(format!("caspar-ograf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("SEVILLE")).unwrap();
    std::fs::create_dir_all(root.join("PAIR")).unwrap();
    std::fs::write(root.join("l3rd.ograf.json"), REAL_EXAMPLE).unwrap();
    std::fs::write(root.join("SEVILLE/one.ograf.json"), REAL_EXAMPLE).unwrap();
    std::fs::write(root.join("PAIR/a.ograf.json"), b"{}").unwrap();
    std::fs::write(root.join("PAIR/b.ograf.json"), b"{}").unwrap();
    let base = root.to_str().unwrap();

    assert_eq!(
        find_manifest(base, "l3rd"),
        Some(root.join("l3rd.ograf.json"))
    );
    assert_eq!(
        find_manifest(base, "SEVILLE"),
        Some(root.join("SEVILLE").join("one.ograf.json"))
    );
    assert_eq!(find_manifest(base, "PAIR"), None, "two manifests: no guess");
    assert_eq!(find_manifest(base, "../x"), None, "no climbing out");
    assert_eq!(find_manifest(base, "missing"), None);
    assert!(load(&root.join("l3rd.ograf.json")).valid);
    assert_eq!(
        load(&root.join("nope.ograf.json")).error,
        "The manifest could not be opened."
    );
    std::fs::remove_dir_all(&root).ok();
}
