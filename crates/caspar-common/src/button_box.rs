//! How Qt lays out and answers a dialog's buttons: `QDialogButtonBox`'s
//! per-platform button order, `QMessageBox`'s standard buttons, default
//! button, escape button and texts, and `QDialog`'s Enter and Esc keys.
//!
//! The C++ client has no own header for this; it is Qt 6.4's
//! `qplatformdialoghelper.cpp` (`buttonRoleLayouts`), `qdialogbuttonbox.cpp`
//! (`layoutButtons`, the show event that makes the first accept button the
//! default), `qmessagebox.cpp` (`detectEscapeButton`, `showNewMessageBox`) and
//! `qdialog.cpp` (`setVisible`, `keyPressEvent`), with the texts of
//! `QPlatformTheme`, `QGnomeTheme` and `QCocoaTheme`. Everything here is
//! checked against Qt itself by `oracle/dialogs/build.sh` (every button set-up
//! the C++ client uses, in all four layouts).
//!
//! The egui drawing lives in [`crate::dialog`] (feature `egui`).

/// The platform button order (`QDialogButtonBox::ButtonLayout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonLayout {
    /// Windows, and Linux desktops Qt does not know (OK to the left of Cancel).
    Win,
    /// macOS (the accept button rightmost).
    Mac,
    /// KDE.
    Kde,
    /// GNOME and the GTK desktops (Cinnamon, Unity, MATE, Xfce, LXDE).
    Gnome,
}

impl ButtonLayout {
    /// All four, in Qt's enum order.
    pub const ALL: [ButtonLayout; 4] = [
        ButtonLayout::Win,
        ButtonLayout::Mac,
        ButtonLayout::Kde,
        ButtonLayout::Gnome,
    ];

    /// The layout the C++ client gets on this machine.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            ButtonLayout::Mac
        } else if cfg!(windows) {
            ButtonLayout::Win
        } else {
            let var = |name: &str| std::env::var(name).unwrap_or_default();
            Self::for_desktop(&detect_desktop(
                &var("XDG_CURRENT_DESKTOP"),
                &var("KDE_FULL_SESSION"),
                &var("GNOME_DESKTOP_SESSION_ID"),
                &var("DESKTOP_SESSION"),
            ))
        }
    }

    /// The layout Qt's Unix platform theme gives for a desktop name as
    /// [`detect_desktop`] returns it (`QGenericUnixTheme::themeNames`: only
    /// exactly "KDE" picks the KDE theme; any of the GTK desktops in a
    /// colon-separated list picks the GNOME one; anything else falls back to
    /// the generic theme, whose layout is WinLayout).
    pub fn for_desktop(desktop: &str) -> Self {
        const GTK: [&str; 6] = ["GNOME", "X-CINNAMON", "UNITY", "MATE", "XFCE", "LXDE"];
        for name in desktop.split(':') {
            if desktop == "KDE" {
                return ButtonLayout::Kde;
            }
            if GTK.contains(&name) {
                return ButtonLayout::Gnome;
            }
        }
        ButtonLayout::Win
    }

    /// Short name, as the oracle writes it.
    pub fn name(self) -> &'static str {
        match self {
            ButtonLayout::Win => "win",
            ButtonLayout::Mac => "mac",
            ButtonLayout::Kde => "kde",
            ButtonLayout::Gnome => "gnome",
        }
    }
}

/// `QGenericUnixServices`' `detectDesktopEnvironment`, from the values of
/// `XDG_CURRENT_DESKTOP`, `KDE_FULL_SESSION`, `GNOME_DESKTOP_SESSION_ID` and
/// `DESKTOP_SESSION` (empty when unset). A `DESKTOP_SESSION` path is reduced
/// to its last part; Qt would first read `DesktopNames` from the `.desktop`
/// file there, which only display managers of old set as a path.
pub fn detect_desktop(
    xdg_current_desktop: &str,
    kde_full_session: &str,
    gnome_session: &str,
    desktop_session: &str,
) -> String {
    if !xdg_current_desktop.is_empty() {
        return xdg_current_desktop.to_ascii_uppercase();
    }
    if !kde_full_session.is_empty() {
        return "KDE".into();
    }
    if !gnome_session.is_empty() {
        return "GNOME".into();
    }
    let session = desktop_session.rsplit('/').next().unwrap_or("");
    match session {
        "gnome" => "GNOME".into(),
        "xfce" => "XFCE".into(),
        "kde" => "KDE".into(),
        _ => "UNKNOWN".into(),
    }
}

/// `QDialogButtonBox::ButtonRole`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonRole {
    /// Accepts the dialog (OK, Save, Open).
    Accept,
    /// Rejects the dialog (Cancel, Close, Abort).
    Reject,
    /// Throws away changes (Discard).
    Destructive,
    /// Does something without closing the dialog.
    Action,
    /// Help.
    Help,
    /// A Yes-like answer.
    Yes,
    /// A No-like answer.
    No,
    /// Resets fields (Reset, Restore Defaults).
    Reset,
    /// Applies changes (Apply).
    Apply,
}

/// The roles in `QDialogButtonBox::buttons()` order (the enum order).
const ROLE_ORDER: [ButtonRole; 9] = [
    ButtonRole::Accept,
    ButtonRole::Reject,
    ButtonRole::Destructive,
    ButtonRole::Action,
    ButtonRole::Help,
    ButtonRole::Yes,
    ButtonRole::No,
    ButtonRole::Reset,
    ButtonRole::Apply,
];

/// `QMessageBox::StandardButton` / `QDialogButtonBox::StandardButton`, in
/// flag order (the order Qt creates them in from a mask).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StandardButton {
    /// OK.
    Ok,
    /// Save.
    Save,
    /// Save All.
    SaveAll,
    /// Open.
    Open,
    /// Yes.
    Yes,
    /// Yes to All.
    YesToAll,
    /// No.
    No,
    /// No to All.
    NoToAll,
    /// Abort.
    Abort,
    /// Retry.
    Retry,
    /// Ignore.
    Ignore,
    /// Close.
    Close,
    /// Cancel.
    Cancel,
    /// Discard.
    Discard,
    /// Help.
    Help,
    /// Apply.
    Apply,
    /// Reset.
    Reset,
    /// Restore Defaults.
    RestoreDefaults,
}

impl StandardButton {
    /// The button's role (`QPlatformDialogHelper::buttonRole`).
    pub fn role(self) -> ButtonRole {
        use StandardButton::*;
        match self {
            Ok | Save | Open | SaveAll | Retry | Ignore => ButtonRole::Accept,
            Cancel | Close | Abort => ButtonRole::Reject,
            Discard => ButtonRole::Destructive,
            Help => ButtonRole::Help,
            Apply => ButtonRole::Apply,
            Yes | YesToAll => ButtonRole::Yes,
            No | NoToAll => ButtonRole::No,
            RestoreDefaults | Reset => ButtonRole::Reset,
        }
    }

    /// The text Qt puts on the button, with its `&` mnemonic: the platform
    /// theme's (`QGnomeTheme` gives OK, Save, Cancel and Close mnemonics and
    /// calls Discard "Close without Saving"; `QCocoaTheme` calls it "Don't
    /// Save"), else `QPlatformTheme::defaultStandardButtonText`.
    pub fn text_with_mnemonic(self, layout: ButtonLayout) -> &'static str {
        use StandardButton::*;
        match (layout, self) {
            (ButtonLayout::Gnome, Ok) => "&OK",
            (ButtonLayout::Gnome, Save) => "&Save",
            (ButtonLayout::Gnome, Cancel) => "&Cancel",
            (ButtonLayout::Gnome, Close) => "&Close",
            (ButtonLayout::Gnome, Discard) => "Close without Saving",
            (ButtonLayout::Mac, Discard) => "Don't Save",
            (_, Ok) => "OK",
            (_, Save) => "Save",
            (_, SaveAll) => "Save All",
            (_, Open) => "Open",
            (_, Yes) => "&Yes",
            (_, YesToAll) => "Yes to &All",
            (_, No) => "&No",
            (_, NoToAll) => "N&o to All",
            (_, Abort) => "Abort",
            (_, Retry) => "Retry",
            (_, Ignore) => "Ignore",
            (_, Close) => "Close",
            (_, Cancel) => "Cancel",
            (_, Discard) => "Discard",
            (_, Help) => "Help",
            (_, Apply) => "Apply",
            (_, Reset) => "Reset",
            (_, RestoreDefaults) => "Restore Defaults",
        }
    }

    /// The text as shown, without the mnemonic `&`.
    pub fn text(self, layout: ButtonLayout) -> String {
        strip_mnemonic(self.text_with_mnemonic(layout))
    }
}

/// Whether button `&` mnemonics are shortcuts here. Qt turns them off on
/// macOS (`qt_sequence_no_mnemonics`; the client never turns them back on),
/// so a button's letter there presses nothing.
pub const MNEMONICS: bool = !cfg!(target_os = "macos");

/// The mnemonic letter of a text with Qt's `&` marker (`&Yes` -> 'Y',
/// `N&o to All` -> 'O'), upper case; `&&` is a plain `&`.
pub fn mnemonic_of(text: &str) -> Option<char> {
    crate::mnemonic::key_of(text)
}

/// Removes Qt's `&` mnemonic markers (`&&` stays one `&`).
pub fn strip_mnemonic(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// One button of a box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxButton {
    /// The text, without mnemonic.
    pub text: String,
    /// The text as Qt has it, with its `&` mnemonic (`&Yes`): what is drawn
    /// (underlined) and what Alt+letter answers to (crate::mnemonic).
    pub label: String,
    /// Its role.
    pub role: ButtonRole,
    /// The standard button it is, if it is one.
    pub standard: Option<StandardButton>,
    /// False for a button set to `Qt::NoFocus` (several of the client's
    /// message boxes do that): it never takes focus, and the dialog never
    /// makes it the default on its own.
    pub focusable: bool,
    /// `setToolTip`, shown on hover (also while disabled, as Qt does);
    /// empty for none.
    pub tooltip: String,
}

impl BoxButton {
    /// A standard button with the layout's text.
    pub fn standard(button: StandardButton, layout: ButtonLayout) -> Self {
        BoxButton {
            text: button.text(layout),
            label: button.text_with_mnemonic(layout).to_string(),
            role: button.role(),
            standard: Some(button),
            focusable: true,
            tooltip: String::new(),
        }
    }

    /// A button with its own text (`addButton(text, role)`).
    pub fn custom(text: impl Into<String>, role: ButtonRole) -> Self {
        let label = text.into();
        BoxButton {
            text: strip_mnemonic(&label),
            label,
            role,
            standard: None,
            focusable: true,
            tooltip: String::new(),
        }
    }
}

/// One place in a laid-out button row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The button at this index of the box's list.
    Button(usize),
    /// A stretch (pushes what follows to the right).
    Stretch,
    /// MacLayout's fixed gap around destructive buttons (28 px).
    Gap,
}

/// MacLayout's gap around destructive buttons: `36 - 8`.
pub const MAC_GAP: f32 = 28.0;

// QPlatformDialogHelper's horizontal layouts. Entries are (role, reverse).
#[derive(Clone, Copy)]
enum L {
    R(ButtonRole, bool),
    Alternate(bool),
    Stretch,
}

fn horizontal(layout: usize) -> &'static [L] {
    use ButtonRole::*;
    use L::*;
    const WIN: [L; 11] = [
        R(Reset, false),
        Stretch,
        R(Yes, false),
        R(Accept, false),
        Alternate(false),
        R(Destructive, false),
        R(No, false),
        R(Action, false),
        R(Reject, false),
        R(Apply, false),
        R(Help, false),
    ];
    const MAC: [L; 11] = [
        R(Help, false),
        R(Reset, false),
        R(Apply, false),
        R(Action, false),
        Stretch,
        R(Destructive, true),
        Alternate(true),
        R(Reject, true),
        R(Accept, true),
        R(No, true),
        R(Yes, true),
    ];
    const KDE: [L; 11] = [
        R(Help, false),
        R(Reset, false),
        Stretch,
        R(Yes, false),
        R(No, false),
        R(Action, false),
        R(Accept, false),
        Alternate(false),
        R(Apply, false),
        R(Destructive, false),
        R(Reject, false),
    ];
    const GNOME: [L; 11] = [
        R(Help, false),
        R(Reset, false),
        Stretch,
        R(Action, false),
        R(Apply, true),
        R(Destructive, true),
        Alternate(true),
        R(Reject, true),
        R(Accept, true),
        R(No, true),
        R(Yes, true),
    ];
    // AndroidLayout's row, which QDialogButtonBox uses for a MacLayout box
    // without any modal button ("Mac modeless").
    const MAC_MODELESS: [L; 11] = [
        R(Help, false),
        R(Reset, false),
        R(Apply, false),
        R(Action, false),
        Stretch,
        R(Reject, true),
        R(No, true),
        R(Destructive, true),
        Alternate(true),
        R(Accept, true),
        R(Yes, true),
    ];
    match layout {
        0 => &WIN,
        1 => &MAC,
        2 => &KDE,
        3 => &GNOME,
        _ => &MAC_MODELESS,
    }
}

/// `QDialogButtonBoxPrivate::layoutButtons` for a horizontal box: the row
/// from left to right. Only the first accept button takes the accept place;
/// the others are "alternate" buttons.
pub fn arrange(buttons: &[BoxButton], layout: ButtonLayout) -> Vec<Slot> {
    let of = |role: ButtonRole| -> Vec<usize> {
        (0..buttons.len())
            .filter(|&i| buttons[i].role == role)
            .collect()
    };
    let mut index = match layout {
        ButtonLayout::Win => 0,
        ButtonLayout::Mac => 1,
        ButtonLayout::Kde => 2,
        ButtonLayout::Gnome => 3,
    };
    let modal = [
        ButtonRole::Accept,
        ButtonRole::Reject,
        ButtonRole::Destructive,
        ButtonRole::Yes,
        ButtonRole::No,
    ];
    if layout == ButtonLayout::Mac && !buttons.iter().any(|b| modal.contains(&b.role)) {
        index = 4;
    }
    let mac = layout == ButtonLayout::Mac && index == 1;
    let accept = of(ButtonRole::Accept);
    let mut out = Vec::new();
    let add = |out: &mut Vec<Slot>, list: &[usize], reverse: bool| {
        if reverse {
            out.extend(list.iter().rev().map(|&i| Slot::Button(i)));
        } else {
            out.extend(list.iter().map(|&i| Slot::Button(i)));
        }
    };
    for entry in horizontal(index) {
        match *entry {
            L::Stretch => out.push(Slot::Stretch),
            L::R(ButtonRole::Accept, _) => {
                if let Some(&first) = accept.first() {
                    out.push(Slot::Button(first));
                }
            }
            L::Alternate(reverse) => {
                if accept.len() > 1 {
                    add(&mut out, &accept[1..], reverse);
                }
            }
            L::R(ButtonRole::Destructive, reverse) => {
                let list = of(ButtonRole::Destructive);
                if mac && !list.is_empty() && out.len() > 1 {
                    out.push(Slot::Gap);
                }
                add(&mut out, &list, reverse);
                if mac && !list.is_empty() {
                    out.push(Slot::Gap);
                }
            }
            L::R(role, reverse) => add(&mut out, &of(role), reverse),
        }
    }
    out
}

/// The buttons' indexes in `QDialogButtonBox::buttons()` order: by role (in
/// the enum's order), then as added.
pub fn qt_buttons_order(buttons: &[BoxButton]) -> Vec<usize> {
    ROLE_ORDER
        .iter()
        .flat_map(|&role| (0..buttons.len()).filter(move |&i| buttons[i].role == role))
        .collect()
}

/// What the keys do in a shown dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    /// The default button (drawn with the default frame).
    pub default: Option<usize>,
    /// The button that has focus when the dialog opens (`None`: no button,
    /// for example a field has it, or every button is `Qt::NoFocus`).
    pub focus: Option<usize>,
    /// The button Enter presses when focus is where the dialog put it
    /// (`None`: Enter does nothing).
    pub enter: Option<usize>,
}

/// The default button, first focus and Enter of a dialog whose button box is
/// laid out as `slots`, as Qt settles them when it is shown (checked by the
/// oracle):
/// - focus: an explicit default (`QMessageBox::setDefaultButton` also gives
///   it focus, even a `Qt::NoFocus` button); else a field before the buttons
///   (`field_first`); else the first focusable button in tab order (the
///   layout order);
/// - default: the focused button (an auto-default push button becomes the
///   default while it has focus); else the explicit default; else the first
///   accept-role button (`QDialogButtonBox`'s show event); else none;
/// - Enter presses the default (`QDialog::keyPressEvent`).
pub fn keys(
    buttons: &[BoxButton],
    slots: &[Slot],
    explicit_default: Option<usize>,
    field_first: bool,
) -> Keys {
    let first_focusable = slots.iter().find_map(|s| match s {
        Slot::Button(i) if buttons[*i].focusable => Some(*i),
        _ => None,
    });
    let focus = match explicit_default {
        Some(d) => Some(d),
        None if field_first => None,
        None => first_focusable,
    };
    let default = focus
        .or(explicit_default)
        .or_else(|| (0..buttons.len()).find(|&i| buttons[i].role == ButtonRole::Accept))
        .or(first_focusable);
    Keys {
        default,
        focus,
        enter: default,
    }
}

/// `QMessageBoxPrivate::detectEscapeButton`: the button Esc presses in a
/// message box (`None`: Esc does nothing there). `details` is the index of a
/// "Show Details..." button, if any.
pub fn message_box_escape(
    buttons: &[BoxButton],
    explicit: Option<usize>,
    details: Option<usize>,
) -> Option<usize> {
    if explicit.is_some() {
        return explicit;
    }
    if let Some(cancel) =
        (0..buttons.len()).find(|&i| buttons[i].standard == Some(StandardButton::Cancel))
    {
        return Some(cancel);
    }
    if buttons.len() == 1 {
        return Some(0);
    }
    if buttons.len() == 2 {
        if let Some(d) = details {
            return Some(1 - d);
        }
    }
    let order = qt_buttons_order(buttons);
    for role in [ButtonRole::Reject, ButtonRole::No] {
        let found: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&i| buttons[i].role == role)
            .collect();
        if found.len() == 1 {
            return Some(found[0]);
        }
    }
    None
}

/// The icon of a message box: one of Qt's standard icons, or one of the
/// client's own pictures where the original calls `setIconPixmap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Icon {
    /// No icon.
    #[default]
    None,
    /// `QMessageBox::Information`.
    Information,
    /// `QMessageBox::Warning`.
    Warning,
    /// `setIconPixmap(QPixmap(":/Graphics/Images/Attention.png"))`.
    Attention,
    /// `setIconPixmap(QPixmap(":/Graphics/Images/Information.png"))`.
    InformationPicture,
    /// `QMessageBox::Critical`.
    Critical,
    /// `QMessageBox::Question`.
    Question,
}

/// A message box as data: what `QMessageBox` shows and how its keys answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSpec {
    /// Window title.
    pub title: String,
    /// The icon.
    pub icon: Icon,
    /// The main text.
    pub text: String,
    /// `setInformativeText`, shown under the text.
    pub informative: String,
    /// `setDetailedText`: shown behind a "Show Details..." button.
    pub detailed: String,
    /// The buttons, in the order they were added.
    pub buttons: Vec<BoxButton>,
    /// `setDefaultButton`.
    pub default: Option<usize>,
    /// `setEscapeButton`.
    pub escape: Option<usize>,
    /// The layout the box is drawn in.
    pub layout: ButtonLayout,
}

/// The text of the details button while the details are hidden / shown.
pub const SHOW_DETAILS: &str = "Show Details...";
/// See [`SHOW_DETAILS`].
pub const HIDE_DETAILS: &str = "Hide Details...";

impl MessageSpec {
    /// An empty box (`QMessageBox box; box.setWindowTitle(title)`), laid out
    /// for this platform.
    pub fn new(title: impl Into<String>) -> Self {
        Self::with_layout(title, ButtonLayout::current())
    }

    /// An empty box laid out as `layout`.
    pub fn with_layout(title: impl Into<String>, layout: ButtonLayout) -> Self {
        MessageSpec {
            title: title.into(),
            icon: Icon::None,
            text: String::new(),
            informative: String::new(),
            detailed: String::new(),
            buttons: Vec::new(),
            default: None,
            escape: None,
            layout,
        }
    }

    /// `QMessageBox::question/information/warning/critical(parent, title,
    /// text, buttons, defaultButton)`: the buttons are added in flag order and,
    /// without `default`, the first accept-role one is the default.
    pub fn standard(
        icon: Icon,
        title: impl Into<String>,
        text: impl Into<String>,
        buttons: &[StandardButton],
        default: Option<StandardButton>,
    ) -> Self {
        let mut spec = MessageSpec::new(title);
        spec.icon = icon;
        spec.text = text.into();
        let mut sorted = buttons.to_vec();
        sorted.sort();
        sorted.dedup();
        for b in sorted {
            let index = spec.add_standard(b);
            if spec.default.is_some() {
                continue;
            }
            if (default.is_none() && b.role() == ButtonRole::Accept) || default == Some(b) {
                spec.default = Some(index);
            }
        }
        spec
    }

    /// `QMessageBox::question(parent, title, text, buttons, default)`; Qt's
    /// own default for `buttons` is Yes | No.
    pub fn question(
        title: impl Into<String>,
        text: impl Into<String>,
        buttons: &[StandardButton],
        default: Option<StandardButton>,
    ) -> Self {
        Self::standard(Icon::Question, title, text, buttons, default)
    }

    /// `QMessageBox::information(parent, title, text)` with its OK button.
    pub fn information(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self::standard(Icon::Information, title, text, &[StandardButton::Ok], None)
    }

    /// `QMessageBox::warning(parent, title, text)` with its OK button.
    pub fn warning(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self::standard(Icon::Warning, title, text, &[StandardButton::Ok], None)
    }

    /// `QMessageBox::critical(parent, title, text)` with its OK button.
    pub fn critical(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self::standard(Icon::Critical, title, text, &[StandardButton::Ok], None)
    }

    /// Sets the icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    /// Sets the text.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// Sets the informative text.
    pub fn informative(mut self, text: impl Into<String>) -> Self {
        self.informative = text.into();
        self
    }

    /// Sets the detailed text.
    pub fn detailed(mut self, text: impl Into<String>) -> Self {
        self.detailed = text.into();
        self
    }

    /// `setStandardButtons`: the standard buttons, created in flag order.
    pub fn standard_buttons(mut self, buttons: &[StandardButton]) -> Self {
        let mut sorted = buttons.to_vec();
        sorted.sort();
        sorted.dedup();
        for b in sorted {
            self.add_standard(b);
        }
        self
    }

    /// `addButton(StandardButton)`; returns its index.
    pub fn add_standard(&mut self, button: StandardButton) -> usize {
        self.buttons.push(BoxButton::standard(button, self.layout));
        self.buttons.len() - 1
    }

    /// `addButton(text, role)`; returns its index.
    pub fn add_button(&mut self, text: impl Into<String>, role: ButtonRole) -> usize {
        self.buttons.push(BoxButton::custom(text, role));
        self.buttons.len() - 1
    }

    /// The index of a standard button.
    pub fn find(&self, button: StandardButton) -> Option<usize> {
        self.buttons.iter().position(|b| b.standard == Some(button))
    }

    /// `setDefaultButton(StandardButton)`.
    pub fn default_button(mut self, button: StandardButton) -> Self {
        self.default = self.find(button);
        self
    }

    /// `setEscapeButton(StandardButton)`.
    pub fn escape_button(mut self, button: StandardButton) -> Self {
        self.escape = self.find(button);
        self
    }

    /// `button(which)->setText(text)`.
    pub fn rename(mut self, button: StandardButton, text: impl Into<String>) -> Self {
        if let Some(i) = self.find(button) {
            let label = text.into();
            self.buttons[i].text = strip_mnemonic(&label);
            self.buttons[i].label = label;
        }
        self
    }

    /// Sets every button to `Qt::NoFocus`, as several of the client's boxes do.
    pub fn no_focus(mut self) -> Self {
        for b in &mut self.buttons {
            b.focusable = false;
        }
        self
    }

    /// The buttons as shown: an OK button when none was added (QMessageBox's
    /// `autoAddOkButton`), then "Show Details..." (action role) when there is
    /// detailed text. Returns the list and the details button's index.
    pub fn shown_buttons(&self) -> (Vec<BoxButton>, Option<usize>) {
        let mut buttons = self.buttons.clone();
        if buttons.is_empty() {
            buttons.push(BoxButton::standard(StandardButton::Ok, self.layout));
        }
        let mut details = None;
        if !self.detailed.is_empty() {
            buttons.push(BoxButton::custom(SHOW_DETAILS, ButtonRole::Action));
            details = Some(buttons.len() - 1);
        }
        (buttons, details)
    }

    /// The row as laid out, the keys, and the button Esc presses.
    pub fn settle(&self) -> Settled {
        let (buttons, details) = self.shown_buttons();
        let slots = arrange(&buttons, self.layout);
        let keys = keys(&buttons, &slots, self.default, false);
        let escape = message_box_escape(&buttons, self.escape, details);
        Settled {
            buttons,
            slots,
            keys,
            escape,
            details,
        }
    }
}

/// A [`MessageSpec`] as Qt settles it when shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    /// The buttons shown (with an added OK or "Show Details...").
    pub buttons: Vec<BoxButton>,
    /// The row, left to right.
    pub slots: Vec<Slot>,
    /// Default, first focus and Enter.
    pub keys: Keys,
    /// The button Esc presses (`None`: Esc does nothing).
    pub escape: Option<usize>,
    /// The "Show Details..." button.
    pub details: Option<usize>,
}

/// A plain dialog's button box (`QDialogButtonBox` in a `QDialog`): the row,
/// and the keys. Esc rejects the dialog (`QDialog::keyPressEvent`), whatever
/// the buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonBoxSpec {
    /// The buttons, in the order added.
    pub buttons: Vec<BoxButton>,
    /// The layout.
    pub layout: ButtonLayout,
    /// A button made the default with `QPushButton::setDefault(true)`.
    pub default: Option<usize>,
}

impl ButtonBoxSpec {
    /// `new QDialogButtonBox(standard)` laid out for this platform.
    pub fn new(standard: &[StandardButton]) -> Self {
        Self::with_layout(standard, ButtonLayout::current())
    }

    /// `new QDialogButtonBox(standard)` laid out as `layout`.
    pub fn with_layout(standard: &[StandardButton], layout: ButtonLayout) -> Self {
        let mut sorted = standard.to_vec();
        sorted.sort();
        sorted.dedup();
        ButtonBoxSpec {
            buttons: sorted
                .into_iter()
                .map(|b| BoxButton::standard(b, layout))
                .collect(),
            layout,
            default: None,
        }
    }

    /// `addButton(text, role)`; returns its index.
    pub fn add_button(&mut self, text: impl Into<String>, role: ButtonRole) -> usize {
        self.buttons.push(BoxButton::custom(text, role));
        self.buttons.len() - 1
    }

    /// `addButton(StandardButton)`; returns its index.
    pub fn add_standard(&mut self, button: StandardButton) -> usize {
        self.buttons.push(BoxButton::standard(button, self.layout));
        self.buttons.len() - 1
    }

    /// The index of a standard button.
    pub fn find(&self, button: StandardButton) -> Option<usize> {
        self.buttons.iter().position(|b| b.standard == Some(button))
    }

    /// `setToolTip` on button `index`.
    pub fn set_tooltip(&mut self, index: usize, tooltip: impl Into<String>) {
        if let Some(b) = self.buttons.get_mut(index) {
            b.tooltip = tooltip.into();
        }
    }

    /// The row, left to right.
    pub fn slots(&self) -> Vec<Slot> {
        arrange(&self.buttons, self.layout)
    }

    /// The keys when the dialog opens; `field_first` when a field before the
    /// box takes the focus.
    pub fn keys(&self, field_first: bool) -> Keys {
        match self.default {
            // setDefault(true) leaves the focus where it is.
            Some(d) => {
                let k = keys(&self.buttons, &self.slots(), None, field_first);
                Keys {
                    default: k.focus.or(Some(d)),
                    focus: k.focus,
                    enter: k.focus.or(Some(d)),
                }
            }
            None => keys(&self.buttons, &self.slots(), None, field_first),
        }
    }

    /// `button->setDefault(true)`.
    pub fn with_default(mut self, index: usize) -> Self {
        self.default = Some(index);
        self
    }
}

/// A row of plain `QPushButton`s in a `QHBoxLayout`, as the client's `.ui`
/// dialogs and hand-built dialogs (Readiness, Rundown Versions, Settings)
/// have them: the order is fixed on every platform. Unlike a
/// `QDialogButtonBox` nothing makes an accept button the default, so the
/// default is the first focusable button, or none (most of the client's OK
/// buttons are `Qt::NoFocus`, so Enter does nothing there; `&OK`'s Alt+O
/// presses them). Esc rejects the dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixedRow {
    /// The buttons (all action role: the role plays no part in a plain row).
    pub buttons: Vec<BoxButton>,
    /// Left to right.
    pub slots: Vec<Slot>,
    /// The texts with their `&` mnemonics.
    pub mnemonics: Vec<String>,
    /// A button made the default with `setDefault(true)`.
    pub default: Option<usize>,
}

impl FixedRow {
    /// An empty row.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a button; `text` may carry a `&` mnemonic.
    pub fn button(mut self, text: &str) -> Self {
        self.slots.push(Slot::Button(self.buttons.len()));
        self.buttons
            .push(BoxButton::custom(text, ButtonRole::Action));
        self.mnemonics.push(text.to_string());
        self
    }

    /// `setToolTip` on the button added last.
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        if let Some(b) = self.buttons.last_mut() {
            b.tooltip = tooltip.into();
        }
        self
    }

    /// Adds a `Qt::NoFocus` button.
    pub fn no_focus_button(mut self, text: &str) -> Self {
        self = self.button(text);
        if let Some(b) = self.buttons.last_mut() {
            b.focusable = false;
        }
        self
    }

    /// Adds a stretch.
    pub fn stretch(mut self) -> Self {
        self.slots.push(Slot::Stretch);
        self
    }

    /// Makes the last button added the default (`setDefault(true)`).
    pub fn as_default(mut self) -> Self {
        self.default = self.buttons.len().checked_sub(1);
        self
    }

    /// The keys when the dialog opens. A focused button is the default while
    /// it has focus; `setDefault` leaves focus where it is.
    pub fn keys(&self, field_first: bool) -> Keys {
        let k = keys(&self.buttons, &self.slots, None, field_first);
        match self.default {
            Some(d) => Keys {
                default: k.focus.or(Some(d)),
                focus: k.focus,
                enter: k.focus.or(Some(d)),
            },
            None => k,
        }
    }

    /// The mnemonic letter of a button (`&OK` -> 'O'), upper case.
    pub fn mnemonic(&self, index: usize) -> Option<char> {
        crate::mnemonic::key_of(self.mnemonics.get(index)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_pick_qts_theme() {
        assert_eq!(ButtonLayout::for_desktop("KDE"), ButtonLayout::Kde);
        // Only the whole string "KDE" picks the KDE theme.
        assert_eq!(ButtonLayout::for_desktop("KDE:PLASMA"), ButtonLayout::Win);
        assert_eq!(
            ButtonLayout::for_desktop("UBUNTU:GNOME"),
            ButtonLayout::Gnome
        );
        assert_eq!(ButtonLayout::for_desktop("X-CINNAMON"), ButtonLayout::Gnome);
        assert_eq!(ButtonLayout::for_desktop("UNKNOWN"), ButtonLayout::Win);
        assert_eq!(detect_desktop("kde", "", "", ""), "KDE");
        assert_eq!(detect_desktop("", "true", "", ""), "KDE");
        assert_eq!(detect_desktop("", "", "x", ""), "GNOME");
        assert_eq!(
            detect_desktop("", "", "", "/usr/share/xsessions/xfce"),
            "XFCE"
        );
        assert_eq!(detect_desktop("", "", "", "lxqt"), "UNKNOWN");
    }

    #[test]
    fn mnemonics_are_removed() {
        assert_eq!(strip_mnemonic("&Yes"), "Yes");
        assert_eq!(strip_mnemonic("N&o to All"), "No to All");
        assert_eq!(strip_mnemonic("Rock && Roll"), "Rock & Roll");
        assert_eq!(
            StandardButton::Discard.text(ButtonLayout::Mac),
            "Don't Save"
        );
        assert_eq!(StandardButton::Cancel.text(ButtonLayout::Gnome), "Cancel");
    }
}
