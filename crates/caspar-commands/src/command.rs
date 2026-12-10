//! One rundown item's command, whatever its type: the `AbstractCommand*` the
//! C++ widgets hold.

use crate::base::CommandBase;
use crate::commands::*;
use crate::ptree::{Ptree, PtreeError};
use crate::xml_writer::XmlWriter;

/// Every command class. The three gateway item types share `Gateway`.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// A MIXER ANCHOR item.
    Anchor(AnchorCommand),
    /// An audio clip item.
    Audio(AudioCommand),
    /// A MIXER BLEND item.
    BlendMode(BlendModeCommand),
    /// A MIXER BRIGHTNESS item.
    Brightness(BrightnessCommand),
    /// A MIXER CHROMA (chroma key) item.
    Chroma(ChromaCommand),
    /// A clear-output item (CLEAR of a layer or channel).
    ClearOutput(ClearOutputCommand),
    /// A MIXER CLIP item.
    Clip(ClipCommand),
    /// A MIXER COMMIT item.
    Commit(CommitCommand),
    /// A MIXER CONTRAST item.
    Contrast(ContrastCommand),
    /// A MIXER CROP item.
    Crop(CropCommand),
    /// A custom-command item (free AMCP per action).
    Custom(CustomCommand),
    /// A DeckLink input item.
    DeckLinkInput(DeckLinkInputCommand),
    /// A fade-to-black item.
    FadeToBlack(FadeToBlackCommand),
    /// A file recorder item.
    FileRecorder(FileRecorderCommand),
    /// A MIXER FILL item.
    Fill(FillCommand),
    /// A gateway item.
    Gateway(GatewayCommand),
    /// A GPI output item.
    GpiOutput(GpiOutputCommand),
    /// A MIXER GRID item.
    Grid(GridCommand),
    /// A group item.
    Group(GroupCommand),
    /// An HTML producer item.
    Html(HtmlCommand),
    /// An HTTP GET item.
    HttpGet(HttpGetCommand),
    /// An HTTP POST item.
    HttpPost(HttpPostCommand),
    /// An image scroller item.
    ImageScroller(ImageScrollerCommand),
    /// A MIXER KEYER item.
    Keyer(KeyerCommand),
    /// A MIXER LEVELS item.
    Levels(LevelsCommand),
    /// A movie (video clip) item.
    Movie(MovieCommand),
    /// An NDI input item.
    NdiInput(NdiInputCommand),
    /// A MIXER OPACITY item.
    Opacity(OpacityCommand),
    /// An OSC output item.
    OscOutput(OscOutputCommand),
    /// A MIXER PERSPECTIVE item.
    Perspective(PerspectiveCommand),
    /// A playout-command item (an action on other items).
    Playout(PlayoutCommand),
    /// A print (channel snapshot) item.
    Print(PrintCommand),
    /// A MIXER CLEAR (reset) item.
    Reset(ResetCommand),
    /// A MIXER ROTATION item.
    Rotation(RotationCommand),
    /// A channel route item.
    RouteChannel(RouteChannelCommand),
    /// A video layer route item.
    RouteVideolayer(RouteVideolayerCommand),
    /// A MIXER SATURATION item.
    Saturation(SaturationCommand),
    /// A separator item.
    Separator(SeparatorCommand),
    /// A shell-command item.
    Shell(ShellCommand),
    /// A solid colour item.
    SolidColor(SolidColorCommand),
    /// A still (image) item.
    Still(StillCommand),
    /// A stop-auto-loops item.
    StopAutoLoops(StopAutoLoopsCommand),
    /// A template item.
    Template(TemplateCommand),
    /// A MIXER VOLUME item.
    Volume(VolumeCommand),
}

macro_rules! each {
    ($self:expr, $c:ident => $body:expr) => {
        match $self {
            Command::Anchor($c) => $body,
            Command::Audio($c) => $body,
            Command::BlendMode($c) => $body,
            Command::Brightness($c) => $body,
            Command::Chroma($c) => $body,
            Command::ClearOutput($c) => $body,
            Command::Clip($c) => $body,
            Command::Commit($c) => $body,
            Command::Contrast($c) => $body,
            Command::Crop($c) => $body,
            Command::Custom($c) => $body,
            Command::DeckLinkInput($c) => $body,
            Command::FadeToBlack($c) => $body,
            Command::FileRecorder($c) => $body,
            Command::Fill($c) => $body,
            Command::Gateway($c) => $body,
            Command::GpiOutput($c) => $body,
            Command::Grid($c) => $body,
            Command::Group($c) => $body,
            Command::Html($c) => $body,
            Command::HttpGet($c) => $body,
            Command::HttpPost($c) => $body,
            Command::ImageScroller($c) => $body,
            Command::Keyer($c) => $body,
            Command::Levels($c) => $body,
            Command::Movie($c) => $body,
            Command::NdiInput($c) => $body,
            Command::Opacity($c) => $body,
            Command::OscOutput($c) => $body,
            Command::Perspective($c) => $body,
            Command::Playout($c) => $body,
            Command::Print($c) => $body,
            Command::Reset($c) => $body,
            Command::Rotation($c) => $body,
            Command::RouteChannel($c) => $body,
            Command::RouteVideolayer($c) => $body,
            Command::Saturation($c) => $body,
            Command::Separator($c) => $body,
            Command::Shell($c) => $body,
            Command::SolidColor($c) => $body,
            Command::Still($c) => $body,
            Command::StopAutoLoops($c) => $body,
            Command::Template($c) => $body,
            Command::Volume($c) => $body,
        }
    };
}

impl Command {
    /// The command for a rundown item type (`Rundown::MOVIE` and so on), with
    /// its defaults: `RundownItemFactory::createWidget`'s choice of command, plus
    /// `GROUP`. None for a type this build does not know.
    pub fn for_item_type(item_type: &str) -> Option<Command> {
        Some(match item_type {
            "BLENDMODE" => Command::BlendMode(BlendModeCommand::default()),
            "BRIGHTNESS" => Command::Brightness(BrightnessCommand::default()),
            "CONTRAST" => Command::Contrast(ContrastCommand::default()),
            "CLIP" => Command::Clip(ClipCommand::default()),
            "CHROMAKEY" => Command::Chroma(ChromaCommand::default()),
            "DECKLINKINPUT" => Command::DeckLinkInput(DeckLinkInputCommand::default()),
            "NDIINPUT" => Command::NdiInput(NdiInputCommand::default()),
            "FILERECORDER" => Command::FileRecorder(FileRecorderCommand::default()),
            "FILL" => Command::Fill(FillCommand::default()),
            "GRID" => Command::Grid(GridCommand::default()),
            "GPIOUTPUT" => Command::GpiOutput(GpiOutputCommand::default()),
            "KEYER" => Command::Keyer(KeyerCommand::default()),
            "LEVELS" => Command::Levels(LevelsCommand::default()),
            "AUDIO" => Command::Audio(AudioCommand::default()),
            "MOVIE" => Command::Movie(MovieCommand::default()),
            "STILL" => Command::Still(StillCommand::default()),
            "OPACITY" => Command::Opacity(OpacityCommand::default()),
            "SATURATION" => Command::Saturation(SaturationCommand::default()),
            "TEMPLATE" => Command::Template(TemplateCommand::default()),
            "VOLUME" => Command::Volume(VolumeCommand::default()),
            "COMMIT" => Command::Commit(CommitCommand::default()),
            "IMAGESCROLLER" => Command::ImageScroller(ImageScrollerCommand::default()),
            "SEPARATOR" => Command::Separator(SeparatorCommand::default()),
            "PRINT" => Command::Print(PrintCommand::default()),
            "CLEAROUTPUT" => Command::ClearOutput(ClearOutputCommand::default()),
            "SOLIDCOLOR" => Command::SolidColor(SolidColorCommand::default()),
            "CUSTOMCOMMAND" => Command::Custom(CustomCommand::default()),
            "OSCOUTPUT" => Command::OscOutput(OscOutputCommand::default()),
            "PLAYOUTCOMMAND" => Command::Playout(PlayoutCommand::default()),
            "FADETOBLACK" => Command::FadeToBlack(FadeToBlackCommand::default()),
            "PERSPECTIVE" => Command::Perspective(PerspectiveCommand::default()),
            "ROTATION" => Command::Rotation(RotationCommand::default()),
            "ANCHOR" => Command::Anchor(AnchorCommand::default()),
            "CROP" => Command::Crop(CropCommand::default()),
            "HTTPGET" => Command::HttpGet(HttpGetCommand::default()),
            "HTTPPOST" => Command::HttpPost(HttpPostCommand::default()),
            "RESET" => Command::Reset(ResetCommand::default()),
            "HTML" => Command::Html(HtmlCommand::default()),
            "ROUTECHANNEL" => Command::RouteChannel(RouteChannelCommand::default()),
            "ROUTEVIDEOLAYER" => Command::RouteVideolayer(RouteVideolayerCommand::default()),
            "AUTOPLAYGATEWAY" => Command::Gateway(GatewayCommand::default()),
            "FOCUSGATEWAY" => Command::Gateway(GatewayCommand::default()),
            "COMMANDGATEWAY" => Command::Gateway(GatewayCommand::default()),
            "STOPAUTOLOOPS" => Command::StopAutoLoops(StopAutoLoopsCommand::default()),
            "SHELLCOMMAND" => Command::Shell(ShellCommand::default()),
            "GROUP" => Command::Group(GroupCommand::default()),
            _ => return None,
        })
    }

    /// The state every command or item shares.
    pub fn base(&self) -> &CommandBase {
        each!(self, c => &c.base)
    }

    /// What the row widgets do with the library model's name: the movie,
    /// still, audio, image scroller and template widgets hand it to their
    /// command when they are built (`command.setVideoName(model.getName())`)
    /// and again when the item's target is changed. It is the name the item
    /// plays; the command does not save it, the row's `<name>` does. Nothing
    /// for the other types.
    pub fn set_media_name(&mut self, name: &str) {
        match self {
            Command::Movie(c) => c.set_video_name(name),
            Command::Still(c) => c.set_image_name(name),
            Command::Audio(c) => c.set_audio_name(name),
            Command::ImageScroller(c) => c.set_image_scroller_name(name),
            Command::Template(c) => c.set_template_name(name),
            _ => {}
        }
    }

    /// The state every command or item shares, for changing.
    pub fn base_mut(&mut self) -> &mut CommandBase {
        each!(self, c => &mut c.base)
    }

    /// `readProperties`: the shared properties, then the command's own.
    ///
    /// An error is what the C++ throws: a value read without a default (the
    /// gateway's) that is not of its type. What was read before it stays read.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base_mut().read_properties(pt)?;
        each!(self, c => c.read_own(pt))
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base().write_properties(writer);
        each!(self, c => c.write_own(writer))
    }

    /// The signals emitted since they were last taken.
    pub fn take_signals(&mut self) -> Vec<&'static str> {
        self.base_mut().signals.take()
    }

    /// The signals emitted since they were last taken, each with its place in
    /// the order of every command's signals (see [`crate::signals`]).
    pub fn take_signals_in_sequence(&mut self) -> Vec<(u64, &'static str)> {
        self.base_mut().signals.take_in_sequence()
    }

    /// [`Command::take_signals_in_sequence`], each `cloneGroupIdChanged` with
    /// whether the command had a clone group id after it.
    pub fn take_signals_in_sequence_linked(&mut self) -> Vec<(u64, &'static str, Option<bool>)> {
        self.base_mut().signals.take_in_sequence_linked()
    }
}

impl std::ops::Deref for Command {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        self.base()
    }
}

impl std::ops::DerefMut for Command {
    fn deref_mut(&mut self) -> &mut CommandBase {
        self.base_mut()
    }
}

impl std::ops::Deref for AnchorCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for AnchorCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<AnchorCommand> for Command {
    fn from(c: AnchorCommand) -> Self {
        Command::Anchor(c)
    }
}

impl AnchorCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for AudioCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for AudioCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<AudioCommand> for Command {
    fn from(c: AudioCommand) -> Self {
        Command::Audio(c)
    }
}

impl AudioCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for BlendModeCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for BlendModeCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<BlendModeCommand> for Command {
    fn from(c: BlendModeCommand) -> Self {
        Command::BlendMode(c)
    }
}

impl BlendModeCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for BrightnessCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for BrightnessCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<BrightnessCommand> for Command {
    fn from(c: BrightnessCommand) -> Self {
        Command::Brightness(c)
    }
}

impl BrightnessCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ChromaCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ChromaCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ChromaCommand> for Command {
    fn from(c: ChromaCommand) -> Self {
        Command::Chroma(c)
    }
}

impl ChromaCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ClearOutputCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ClearOutputCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ClearOutputCommand> for Command {
    fn from(c: ClearOutputCommand) -> Self {
        Command::ClearOutput(c)
    }
}

impl ClearOutputCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ClipCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ClipCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ClipCommand> for Command {
    fn from(c: ClipCommand) -> Self {
        Command::Clip(c)
    }
}

impl ClipCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for CommitCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for CommitCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<CommitCommand> for Command {
    fn from(c: CommitCommand) -> Self {
        Command::Commit(c)
    }
}

impl CommitCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ContrastCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ContrastCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ContrastCommand> for Command {
    fn from(c: ContrastCommand) -> Self {
        Command::Contrast(c)
    }
}

impl ContrastCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for CropCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for CropCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<CropCommand> for Command {
    fn from(c: CropCommand) -> Self {
        Command::Crop(c)
    }
}

impl CropCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for CustomCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for CustomCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<CustomCommand> for Command {
    fn from(c: CustomCommand) -> Self {
        Command::Custom(c)
    }
}

impl CustomCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for DeckLinkInputCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for DeckLinkInputCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<DeckLinkInputCommand> for Command {
    fn from(c: DeckLinkInputCommand) -> Self {
        Command::DeckLinkInput(c)
    }
}

impl DeckLinkInputCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for FadeToBlackCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for FadeToBlackCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<FadeToBlackCommand> for Command {
    fn from(c: FadeToBlackCommand) -> Self {
        Command::FadeToBlack(c)
    }
}

impl FadeToBlackCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for FileRecorderCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for FileRecorderCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<FileRecorderCommand> for Command {
    fn from(c: FileRecorderCommand) -> Self {
        Command::FileRecorder(c)
    }
}

impl FileRecorderCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for FillCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for FillCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<FillCommand> for Command {
    fn from(c: FillCommand) -> Self {
        Command::Fill(c)
    }
}

impl FillCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for GatewayCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for GatewayCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<GatewayCommand> for Command {
    fn from(c: GatewayCommand) -> Self {
        Command::Gateway(c)
    }
}

impl GatewayCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for GpiOutputCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for GpiOutputCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<GpiOutputCommand> for Command {
    fn from(c: GpiOutputCommand) -> Self {
        Command::GpiOutput(c)
    }
}

impl GpiOutputCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for GridCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for GridCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<GridCommand> for Command {
    fn from(c: GridCommand) -> Self {
        Command::Grid(c)
    }
}

impl GridCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for GroupCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for GroupCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<GroupCommand> for Command {
    fn from(c: GroupCommand) -> Self {
        Command::Group(c)
    }
}

impl GroupCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for HtmlCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for HtmlCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<HtmlCommand> for Command {
    fn from(c: HtmlCommand) -> Self {
        Command::Html(c)
    }
}

impl HtmlCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for HttpGetCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for HttpGetCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<HttpGetCommand> for Command {
    fn from(c: HttpGetCommand) -> Self {
        Command::HttpGet(c)
    }
}

impl HttpGetCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for HttpPostCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for HttpPostCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<HttpPostCommand> for Command {
    fn from(c: HttpPostCommand) -> Self {
        Command::HttpPost(c)
    }
}

impl HttpPostCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ImageScrollerCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ImageScrollerCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ImageScrollerCommand> for Command {
    fn from(c: ImageScrollerCommand) -> Self {
        Command::ImageScroller(c)
    }
}

impl ImageScrollerCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for KeyerCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for KeyerCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<KeyerCommand> for Command {
    fn from(c: KeyerCommand) -> Self {
        Command::Keyer(c)
    }
}

impl KeyerCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for LevelsCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for LevelsCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<LevelsCommand> for Command {
    fn from(c: LevelsCommand) -> Self {
        Command::Levels(c)
    }
}

impl LevelsCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for MovieCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for MovieCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<MovieCommand> for Command {
    fn from(c: MovieCommand) -> Self {
        Command::Movie(c)
    }
}

impl MovieCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for NdiInputCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for NdiInputCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<NdiInputCommand> for Command {
    fn from(c: NdiInputCommand) -> Self {
        Command::NdiInput(c)
    }
}

impl NdiInputCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for OpacityCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for OpacityCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<OpacityCommand> for Command {
    fn from(c: OpacityCommand) -> Self {
        Command::Opacity(c)
    }
}

impl OpacityCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for OscOutputCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for OscOutputCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<OscOutputCommand> for Command {
    fn from(c: OscOutputCommand) -> Self {
        Command::OscOutput(c)
    }
}

impl OscOutputCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for PerspectiveCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for PerspectiveCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<PerspectiveCommand> for Command {
    fn from(c: PerspectiveCommand) -> Self {
        Command::Perspective(c)
    }
}

impl PerspectiveCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for PlayoutCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for PlayoutCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<PlayoutCommand> for Command {
    fn from(c: PlayoutCommand) -> Self {
        Command::Playout(c)
    }
}

impl PlayoutCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for PrintCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for PrintCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<PrintCommand> for Command {
    fn from(c: PrintCommand) -> Self {
        Command::Print(c)
    }
}

impl PrintCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ResetCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ResetCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ResetCommand> for Command {
    fn from(c: ResetCommand) -> Self {
        Command::Reset(c)
    }
}

impl ResetCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for RotationCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for RotationCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<RotationCommand> for Command {
    fn from(c: RotationCommand) -> Self {
        Command::Rotation(c)
    }
}

impl RotationCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for RouteChannelCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for RouteChannelCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<RouteChannelCommand> for Command {
    fn from(c: RouteChannelCommand) -> Self {
        Command::RouteChannel(c)
    }
}

impl RouteChannelCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for RouteVideolayerCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for RouteVideolayerCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<RouteVideolayerCommand> for Command {
    fn from(c: RouteVideolayerCommand) -> Self {
        Command::RouteVideolayer(c)
    }
}

impl RouteVideolayerCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for SaturationCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for SaturationCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<SaturationCommand> for Command {
    fn from(c: SaturationCommand) -> Self {
        Command::Saturation(c)
    }
}

impl SaturationCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for SeparatorCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for SeparatorCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<SeparatorCommand> for Command {
    fn from(c: SeparatorCommand) -> Self {
        Command::Separator(c)
    }
}

impl SeparatorCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for ShellCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for ShellCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<ShellCommand> for Command {
    fn from(c: ShellCommand) -> Self {
        Command::Shell(c)
    }
}

impl ShellCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for SolidColorCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for SolidColorCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<SolidColorCommand> for Command {
    fn from(c: SolidColorCommand) -> Self {
        Command::SolidColor(c)
    }
}

impl SolidColorCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for StillCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for StillCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<StillCommand> for Command {
    fn from(c: StillCommand) -> Self {
        Command::Still(c)
    }
}

impl StillCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for StopAutoLoopsCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for StopAutoLoopsCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<StopAutoLoopsCommand> for Command {
    fn from(c: StopAutoLoopsCommand) -> Self {
        Command::StopAutoLoops(c)
    }
}

impl StopAutoLoopsCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for TemplateCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for TemplateCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<TemplateCommand> for Command {
    fn from(c: TemplateCommand) -> Self {
        Command::Template(c)
    }
}

impl TemplateCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}

impl std::ops::Deref for VolumeCommand {
    type Target = CommandBase;

    fn deref(&self) -> &CommandBase {
        &self.base
    }
}

impl std::ops::DerefMut for VolumeCommand {
    fn deref_mut(&mut self) -> &mut CommandBase {
        &mut self.base
    }
}

impl From<VolumeCommand> for Command {
    fn from(c: VolumeCommand) -> Self {
        Command::Volume(c)
    }
}

impl VolumeCommand {
    /// `readProperties`: the shared properties, then this type's own.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.base.read_properties(pt)?;
        self.read_own(pt)
    }

    /// `writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        self.base.write_properties(writer);
        self.write_own(writer)
    }
}
