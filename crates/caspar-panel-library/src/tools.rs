//! The Tools page: the fixed catalogue `LibraryWidget::setupTools` builds.
//!
//! Every tool row has the shape `name, "0", label, "", TYPE, "0"`, under one of
//! three category rows. The category rows carry only a name.

use crate::rows::Row;

/// The three top-level rows of the Tools tree, from `LibraryWidget.ui`. Each is
/// drawn white on rgb(45, 45, 45).
pub const CATEGORIES: [&str; 3] = ["Library", "Mixer", "Other"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// One entry of the Tools tree.
pub struct Tool {
    /// Index into [`CATEGORIES`].
    pub category: usize,
    /// Its icon resource.
    pub icon: &'static str,
    /// Column 0, what the operator reads.
    pub name: &'static str,
    /// Column 2, the label a new rundown item gets.
    pub label: &'static str,
    /// Column 4, the rundown item type (`Rundown::*` in `Global.h`).
    pub kind: &'static str,
}

impl Tool {
    /// Its tree row.
    pub fn row(&self) -> Row {
        Row {
            cols: vec![
                self.name.to_string(),
                "0".to_string(),
                self.label.to_string(),
                String::new(),
                self.kind.to_string(),
                "0".to_string(),
                String::new(),
            ],
            icon: self.icon,
            tooltip: None,
        }
    }
}

/// A category row, as the original's top-level items: column 0 only.
pub fn category_row(category: usize) -> Row {
    Row {
        cols: vec![CATEGORIES[category].to_string()],
        icon: "",
        tooltip: None,
    }
}

/// In the order `setupTools` adds them.
pub const TOOLS: [Tool; 45] = [
    Tool {
        category: 0,
        icon: ":/Graphics/Images/AudioSmall.png",
        name: "Audio",
        label: "Audio",
        kind: "AUDIO",
    },
    Tool {
        category: 0,
        icon: ":/Graphics/Images/StillSmall.png",
        name: "Image",
        label: "Image",
        kind: "STILL",
    },
    Tool {
        category: 0,
        icon: ":/Graphics/Images/ImageScrollerSmall.png",
        name: "Image Scroller",
        label: "Image Scroller",
        kind: "IMAGESCROLLER",
    },
    Tool {
        category: 0,
        icon: ":/Graphics/Images/TemplateSmall.png",
        name: "Template",
        label: "Template",
        kind: "TEMPLATE",
    },
    Tool {
        category: 0,
        icon: ":/Graphics/Images/MovieSmall.png",
        name: "Video",
        label: "Video",
        kind: "MOVIE",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/AnchorSmall.png",
        name: "Anchor Point",
        label: "Anchor Point",
        kind: "ANCHOR",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/BlendModeSmall.png",
        name: "Blend Mode",
        label: "Blend Mode",
        kind: "BLENDMODE",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/BrightnessSmall.png",
        name: "Brightness",
        label: "Brightness",
        kind: "BRIGHTNESS",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/ChromaSmall.png",
        name: "Chroma Key",
        label: "Chroma Key",
        kind: "CHROMAKEY",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/ClipSmall.png",
        name: "Clipping",
        label: "Clipping",
        kind: "CLIP",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/CommitSmall.png",
        name: "Commit",
        label: "Commit",
        kind: "COMMIT",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/ContrastSmall.png",
        name: "Contrast",
        label: "Contrast",
        kind: "CONTRAST",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/CropSmall.png",
        name: "Crop",
        label: "Crop",
        kind: "CROP",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/PerspectiveSmall.png",
        name: "Distort",
        label: "Distort",
        kind: "PERSPECTIVE",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/GridSmall.png",
        name: "Grid",
        label: "Grid",
        kind: "GRID",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/LevelsSmall.png",
        name: "Levels",
        label: "Levels",
        kind: "LEVELS",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/KeyerSmall.png",
        name: "Mask",
        label: "Mask",
        kind: "KEYER",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/OpacitySmall.png",
        name: "Opacity",
        label: "Opacity",
        kind: "OPACITY",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/ResetSmall.png",
        name: "Reset",
        label: "Reset",
        kind: "RESET",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/RotationSmall.png",
        name: "Rotation",
        label: "Rotation",
        kind: "ROTATION",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/SaturationSmall.png",
        name: "Saturation",
        label: "Saturation",
        kind: "SATURATION",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/FillSmall.png",
        name: "Transform",
        label: "Transform",
        kind: "FILL",
    },
    Tool {
        category: 1,
        icon: ":/Graphics/Images/VolumeSmall.png",
        name: "Volume",
        label: "Volume",
        kind: "VOLUME",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/gatewaySmall.png",
        name: "Gateway",
        label: "Gateway",
        kind: "FOCUSGATEWAY",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/gatewaySmall.png",
        name: "Autoplay Gateway",
        label: "Autoplay Gateway",
        kind: "AUTOPLAYGATEWAY",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/gatewaySmall.png",
        name: "Command Gateway",
        label: "Command Gateway",
        kind: "COMMANDGATEWAY",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/SnapshotSmall.png",
        name: "Channel Snapshot",
        label: "Channel Snapshot",
        kind: "PRINT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/ClearSmall.png",
        name: "Clear Output",
        label: "Clear Output",
        kind: "CLEAROUTPUT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/ClearSmall.png",
        name: "Stop All Auto-Loops",
        label: "Stop All Auto-Loops",
        kind: "STOPAUTOLOOPS",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/CustomCommandSmall.png",
        name: "Custom Command",
        label: "Custom Command",
        kind: "CUSTOMCOMMAND",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/DeckLinkProducerSmall.png",
        name: "DeckLink Input",
        label: "DeckLink Input",
        kind: "DECKLINKINPUT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/NdiInputSmall.png",
        name: "NDI Input",
        label: "NDI Input",
        kind: "NDIINPUT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/FadeToBlackSmall.png",
        name: "Fade Out",
        label: "Fade Out",
        kind: "FADETOBLACK",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/FileRecorderSmall.png",
        name: "File Recorder",
        label: "File Recorder",
        kind: "FILERECORDER",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/GpiOutputSmall.png",
        name: "GPI Output",
        label: "GPI Output",
        kind: "GPIOUTPUT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/HtmlSmall.png",
        name: "HTML Page",
        label: "HTML Page",
        kind: "HTML",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/HttpGetSmall.png",
        name: "HTTP GET Request",
        label: "HTTP GET Request",
        kind: "HTTPGET",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/HttpPostSmall.png",
        name: "HTTP POST Request",
        label: "HTTP POST Request",
        kind: "HTTPPOST",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/CustomCommandSmall.png",
        name: "Shell Command",
        label: "Shell Command",
        kind: "SHELLCOMMAND",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/OscOutputSmall.png",
        name: "OSC Output",
        label: "OSC Output",
        kind: "OSCOUTPUT",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/PlayoutCommandSmall.png",
        name: "Playout Command",
        label: "Playout Command",
        kind: "PLAYOUTCOMMAND",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/RouteChannelSmall.png",
        name: "Route Channel",
        label: "Route Channel",
        kind: "ROUTECHANNEL",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/RouteVideolayerSmall.png",
        name: "Route Video Layer",
        label: "Route Video Layer",
        kind: "ROUTEVIDEOLAYER",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/SeparatorSmall.png",
        name: "Separator",
        label: "",
        kind: "SEPARATOR",
    },
    Tool {
        category: 2,
        icon: ":/Graphics/Images/SolidColorSmall.png",
        name: "Solid Color",
        label: "Solid Color",
        kind: "SOLIDCOLOR",
    },
];

/// The tools under one category, in order.
pub fn tools_in(category: usize) -> impl Iterator<Item = &'static Tool> {
    TOOLS.iter().filter(move |t| t.category == category)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_matches_set_up_tools() {
        assert_eq!(tools_in(0).count(), 5);
        assert_eq!(tools_in(1).count(), 18);
        assert_eq!(tools_in(2).count(), 22);

        let names: Vec<&str> = tools_in(0).map(|t| t.name).collect();
        assert_eq!(
            names,
            ["Audio", "Image", "Image Scroller", "Template", "Video"]
        );
    }

    #[test]
    fn the_display_name_is_not_always_the_type() {
        let find = |name: &str| TOOLS.iter().find(|t| t.name == name).unwrap();
        assert_eq!(find("Distort").kind, "PERSPECTIVE");
        assert_eq!(find("Mask").kind, "KEYER");
        assert_eq!(find("Transform").kind, "FILL");
        assert_eq!(find("Channel Snapshot").kind, "PRINT");
        assert_eq!(find("Fade Out").kind, "FADETOBLACK");
        assert_eq!(find("Gateway").kind, "FOCUSGATEWAY");
    }

    #[test]
    fn a_separator_has_no_label() {
        let separator = TOOLS.iter().find(|t| t.kind == "SEPARATOR").unwrap();
        assert_eq!(separator.label, "");
        assert_eq!(
            separator.row().cols,
            ["Separator", "0", "", "", "SEPARATOR", "0", ""]
        );
    }
}
