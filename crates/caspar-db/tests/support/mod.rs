//! Printing models the way the oracles print them, shared by the tests that
//! compare with the C++ client.

#![allow(dead_code)]

use caspar_db::*;

pub fn device(m: &DeviceModel) -> String {
    format!(
        "Device{{{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}}}",
        m.id,
        m.name,
        m.address,
        m.port,
        m.username,
        m.password,
        m.description,
        m.version,
        m.shadow,
        m.channels,
        m.channel_formats,
        m.preview_channel,
        m.locked_channel,
        m.template_path,
        m.media_path,
        m.server_path
    )
}

pub fn library(m: &LibraryModel) -> String {
    format!(
        "Library{{{}|{}|{}|{}|{}|{}|{}|{}|{}}}",
        m.id,
        m.label,
        m.name,
        m.device_name,
        m.r#type,
        m.thumbnail_id,
        m.timecode,
        m.size,
        m.timestamp.as_deref().unwrap_or("")
    )
}

pub fn thumbnail(m: &ThumbnailModel) -> String {
    format!(
        "Thumbnail{{{}|{}|{}|{}|{}|{}}}",
        m.id, m.data, m.timestamp, m.size, m.name, m.address
    )
}

pub fn format_model(m: &FormatModel) -> String {
    format!(
        "Format{{{}|{}|{}|{}|{}}}",
        m.id, m.name, m.width, m.height, m.frames_per_second
    )
}

pub fn preset(m: &PresetModel) -> String {
    format!("Preset{{{}|{}|{}}}", m.id, m.name, m.value)
}

pub fn layout_preset(m: &LayoutPresetModel) -> String {
    format!("LayoutPreset{{{}|{}|{}|{}}}", m.id, m.name, m.scope, m.data)
}

pub fn osc_output(m: &OscOutputModel) -> String {
    format!(
        "OscOutput{{{}|{}|{}|{}|{}}}",
        m.id, m.name, m.address, m.port, m.description
    )
}

pub fn configuration(m: &ConfigurationModel) -> String {
    format!("Configuration{{{}|{}|{}}}", m.id, m.name, m.value)
}

pub fn gpi_port(m: &GpiPortModel) -> String {
    format!(
        "GpiPort{{{}|{}|{}}}",
        m.port,
        if m.rising_edge { "1" } else { "0" },
        m.action
    )
}

pub fn gpo_port(m: &GpoPortModel) -> String {
    format!(
        "GpoPort{{{}|{}|{}}}",
        m.port,
        if m.rising_edge { "1" } else { "0" },
        m.pulse_length_millis
    )
}

pub fn type_model(m: &TypeModel) -> String {
    format!("Type{{{}|{}}}", m.id, m.name)
}

pub struct Out(pub String);

impl Out {
    pub fn line(&mut self, line: impl AsRef<str>) {
        self.0.push_str(line.as_ref());
        self.0.push('\n');
    }

    pub fn list<T>(&mut self, label: &str, models: &[T], show: impl Fn(&T) -> String) {
        self.line(format!("{label} -> {}", models.len()));
        for m in models {
            self.line(format!("  {}", show(m)));
        }
    }

    pub fn id_values(&mut self, name: &str, label: &str, models: &[(i32, String)]) {
        self.line(format!("{label} -> {}", models.len()));
        for (id, value) in models {
            self.line(format!("  {name}{{{id}|{value}}}"));
        }
    }
}

/// What compat_oracle's `open` does and prints.
pub fn open(db: &Database) -> String {
    let mut out = Out(String::new());
    match db.initialize() {
        Ok(()) => out.line("OK"),
        Err(error) => {
            out.line(format!("FATAL: {error}"));
            return out.0;
        }
    }

    out.line(format!(
        "DatabaseVersion = {}",
        configuration(&db.get_configuration_by_name("DatabaseVersion"))
    ));
    for name in [
        "TwiceStored",
        "EmptySetting",
        "PreviewLegacyMode",
        "MeterPeakHold",
        "NetworkCache",
    ] {
        out.line(format!(
            "{name} = {}",
            configuration(&db.get_configuration_by_name(name))
        ));
    }
    let all = db.get_all_configurations();
    out.line(format!("getAllConfigurations -> {}", all.len()));
    for (k, v) in &all {
        out.line(format!("  {k}={v}"));
    }
    out.list("getDevice()", &db.get_devices(), device);
    out.list("getFormat()", &db.get_formats(), format_model);
    out.list("getPreset()", &db.get_presets(), preset);
    out.list(
        "getLayoutPresets(panel)",
        &db.get_layout_presets("panel"),
        layout_preset,
    );
    out.list(
        "getLayoutPresets(simple)",
        &db.get_layout_presets("simple"),
        layout_preset,
    );
    out.list("getOpenRecent()", &db.get_open_recent(), |s| s.clone());
    let pairs = |v: Vec<(i32, String)>| v;
    out.id_values(
        "BlendMode",
        "getBlendMode()",
        &pairs(
            db.get_blend_modes()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Chroma",
        "getChroma()",
        &pairs(
            db.get_chromas()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Direction",
        "getDirection()",
        &pairs(
            db.get_directions()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Transition",
        "getTransition()",
        &pairs(
            db.get_transitions()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.id_values(
        "Tween",
        "getTween()",
        &pairs(
            db.get_tweens()
                .into_iter()
                .map(|m| (m.id, m.value))
                .collect(),
        ),
    );
    out.list("getType()", &db.get_types(), type_model);
    out.list("getOscOutput()", &db.get_osc_outputs(), osc_output);
    out.list("getGpiPorts()", &db.get_gpi_ports(), gpi_port);
    out.list("getGpoPorts()", &db.get_gpo_ports(), gpo_port);
    out.list("getLibraryMedia()", &db.get_library_media(), library);
    out.list("getLibraryTemplate()", &db.get_library_template(), library);
    out.list("getLibraryData()", &db.get_library_data(), library);
    for d in db.get_devices() {
        out.list(
            &format!("getLibraryByDeviceId({})", d.name),
            &db.get_library_by_device_id(d.id),
            library,
        );
        out.list(
            &format!("getThumbnailByDeviceAddress({})", d.address),
            &db.get_thumbnail_by_device_address(&d.address),
            thumbnail,
        );
    }
    out.0
}
