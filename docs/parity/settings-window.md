# Settings in the window: C++ vs Rust (item 162)

Re-audit of the Settings dialog after the wave-9 settings services merged. For every Settings
section, tab and field, the change is made in the real window on both sides, OK is pressed, and the
database rows and the side effects are compared. The original is inkvolcano/casparcg-client `main`
(commit pinned in `crates/caspar-ui/tests/golden/settings_window.ORIGINAL_COMMIT`).

## How it is checked

| | C++ (oracle) | Rust (test) |
|---|---|---|
| Driver | `oracle/settings_window/settings_window_oracle.cpp` builds the real `SettingsDialog` offscreen (`QT_QPA_PLATFORM=offscreen`) over a fresh `Database.s3db`, finds every input on every tab and changes it like a user (toggle, spin `+singleStep`, next combo entry with `activated`, typed text with `textEdited`/`editingFinished`, slider step with `sliderReleased`, hotkey `Ctrl+Shift+F12`) | `crates/caspar-ui/tests/settings_window.rs` drives the egui window (`Services::settings_ui`) with `egui_kittest` through AccessKit: clicks, value sets, typed text + Enter, combo item clicks, key presses |
| Per field | restore the pristine DB, open the dialog, change one field, OK, diff every table | fresh `Services::start` (in-memory DB), open Settings, change the same field (found by section, tab, label and kind), OK, pump, diff every table |
| Signals | every `EventManager` signal and the dialog's own signals, recorded through `qt_metacall` | `caspar_core` bus events by `Event::name()`, `take_hotkeys_changed`, `ShellGpi::binding_changes` |
| Effects | channel colour statics, header colours (`ColorCache`), meter clip, Sheet Cache Server running, Keep Awake, stylesheet change | the same probes after applying `take_appearance_changes()` as `CasparApp` does every frame |
| Output | `crates/caspar-ui/tests/golden/settings_window.golden` (228 inputs) | compared as sets of written rows, signals and effects |

Run it: `oracle/settings_window/build.sh <casparcg-client clone>` (needs the full C++ client build
deps, see the venue-acceptance notes) rewrites the golden file; `cargo test -p caspar-ui --test
settings_window` compares. `SETTINGS_WINDOW_REPORT=<file>` writes the per-field table below,
`SETTINGS_WINDOW_ONLY=<label>` runs one field. Differences that are allowed are listed with a reason
in `tests/golden/settings_window.known`; a known line that stops differing fails the test too, so
the list cannot go stale.

A second test, `ok_alone_writes_what_the_original_writes`, presses OK with nothing changed: both
sides write the same rows.

**QSettings:** the C++ Settings dialog writes no QSettings at all; every setting, layout row and
preset lives in `Database.s3db`. Only Template Push uses QSettings, and that is covered by
the settings differential (item 171) in caspar-settings. So the QSettings column of this
audit is empty by design.

## Result

- 228 inputs in the original. 220 write exactly the same rows, fire the same signals and have the
  same effects in Rust (Keep Awake and the Live Stream Try preset match since PR #129 merged).
- 3 differ on purpose (Look sliders, below).
- 5 are not changed in the original either (disabled until another box is ticked, or a list with
  nothing saved yet).

### Fixed in this pass

- **GPI tab columns swapped:** Rust drew the edge combo left of the action combo; the C++ form has
  the action at x=200 and the edge at x=358. Now in the original order.
- **GPI action names:** Rust showed "Play", "Pause", "Clear", "Clear channel"; the `.ui` file says
  "Play Now", "Pause / Resume", "Clear Video Layer", "Clear Channel".
- **Live Stream parameters typed then OK:** the typed text was dropped unless the field lost focus
  first. It is now kept in the dialog's fields and saved on OK, as `editingFinished` + accept do in C++.
- **Live Stream Try preset:** picking a preset wrote the row but the text field kept the old value.
  It now shows the preset.
- `ShellGpi::binding_changes()` added so tests can see the `gpiBindingChanged` signal.

### Deliberate differences

| Setting | Original | Rust | Why |
|---|---|---|---|
| Look: Color offset, Saturation, Lightness | moving any slider sets all four channel colour statics from the slider positions, so the angle runs at 137.5 (slider integer) until the client restarts, while 137.508 is stored | the window reads what is stored (137.508) | the stored value is what the original shows after a restart; a live colour shift by 0.008° is a quantisation slip, not a feature |

## Every field

| Where | Setting | Change in the window | Written (original) | Signals / effects (original) | Rust |
|---|---|---|---|---|---|
| General | Start in fullscreen | toggle off -> on | `StartFullscreen=true` |  | same |
| General | Theme | choose Flat -> Light | `Theme=Light` |  | same |
| General | Font size | set 12 -> 13 | `FontSize=13` | restyled | same |
| General | Use drop frame notation | toggle off -> on | `UseDropFrameNotation=true` |  | same |
| General | Refresh library automatically | toggle off -> on | `AutoRefreshLibrary=true` | event:autoRefreshLibrary | same |
| General | Interval | not changed: disabled | | | |
| General | Show thumbnail tooltip | toggle on -> off | `ShowThumbnailTooltip=false` |  | same |
| General | Store thumbnails in database | toggle on -> off | `StoreThumbnailsInDatabase=false` |  | same |
| General | Keep this machine awake while the client runs | toggle on -> off | `KeepAwake=false` | keep-awake=off | same |
| Rundown | Count video progress down | toggle on -> off | `ReverseOscTime=false` |  | same |
| Rundown | Disable in and out points in video progress | toggle on -> off | `DisableInAndOutPoints=false` |  | same |
| Rundown | Mark used items (Windows and Linux only) | toggle off -> on | `MarkUsedItems=true` |  | same |
| Rundown | Use freeze on load for video items | toggle off -> on | `UseFreezeOnLoad=true` |  | same |
| Rundown | Duration format | choose Human Readable -> Timecode (HH:MM:SS) | `DurationFormat=Timecode` | event:unitSettingsChanged | same |
| Rundown | Delay in | choose Milliseconds -> Frames | `DelayType=Frames` | event:unitSettingsChanged | same |
| Rundown | Duration in | choose Milliseconds -> Frames | `DurationUnit=Frames` | event:unitSettingsChanged | same |
| Rundown | OSC update rate | set 200 -> 210 | `OscRefreshRate=210` |  | same |
| Rundown | Undo history limit | set 50 -> 60 | `UndoHistoryLimit=60` | event:undoLimitChanged | same |
| Rundown | Repository URL | type  -> Changed text | `RundownRepository=Changed text` |  | same |
| Rundown | Repository port | type 8250 -> 8251 | `RepositoryPort=8251` |  | same |
| Rundown | Keep a recovery copy of unsaved rundowns | toggle on -> off | `AutoSaveEnabled=false` |  | same |
| Rundown | Recovery copy every | set 3 -> 4 | `AutoSaveMinutes=4` |  | same |
| Rundown | Mark items whose media is missing when a rundown opens | toggle on -> off | `WarnMissingMedia=false` |  | same |
| Rundown | Reference picture from preview | choose Automatic: NDI if the channel has an output, else a server still -> NDI only | `ReferencePictureSource=ndi` |  | same |
| Rundown | Allow Shell Command items to run | toggle off -> on | `AllowShellCommands=true` |  | same |
| Rundown | Rundown versions kept | set 10 -> 11 | `RundownVersionsKept=11` |  | same |
| Rundown | As-run log kept | set 30 -> 31 | `AsRunDays=31` |  | same |
| Rundown | As-run folder | type  -> Changed text | `AsRunFolder=Changed text` |  | same |
| Rundown | Client logs kept | set 30 -> 31 | `LogDays=31` |  | same |
| Rundown | Frozen clip alarm after | set 3 -> 4 | `FrozenAlarmSeconds=4` |  | same |
| Rundown | Watch folders check every | set 15 -> 16 | `WatchFolderSeconds=16` |  | same |
| Rundown | Gateway re-check every | set 30 -> 31 | `GatewayRecheckSeconds=31` |  | same |
| Hotkeys | Stop | keys F1 -> Ctrl+Shift+F12 | `HotkeyStop=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Stop #2 | keys  -> Ctrl+Shift+F12 | `HotkeyStopAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Play | keys F2 -> Ctrl+Shift+F12 | `HotkeyPlay=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Play #2 | keys  -> Ctrl+Shift+F12 | `HotkeyPlayAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Play Now | keys  -> Ctrl+Shift+F12 | `HotkeyPlayNow=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Play Now #2 | keys  -> Ctrl+Shift+F12 | `HotkeyPlayNowAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Load | keys F3 -> Ctrl+Shift+F12 | `HotkeyLoad=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Load #2 | keys  -> Ctrl+Shift+F12 | `HotkeyLoadAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Pause / Resume | keys F4 -> Ctrl+Shift+F12 | `HotkeyPauseResume=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Pause / Resume #2 | keys  -> Ctrl+Shift+F12 | `HotkeyPauseResumeAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Next | keys F5 -> Ctrl+Shift+F12 | `HotkeyNext=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Next #2 | keys  -> Ctrl+Shift+F12 | `HotkeyNextAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Update | keys F6 -> Ctrl+Shift+F12 | `HotkeyUpdate=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Update #2 | keys  -> Ctrl+Shift+F12 | `HotkeyUpdateAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Invoke | keys F7 -> Ctrl+Shift+F12 | `HotkeyInvoke=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Invoke #2 | keys  -> Ctrl+Shift+F12 | `HotkeyInvokeAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Preview | keys F8 -> Ctrl+Shift+F12 | `HotkeyPreview=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Preview #2 | keys  -> Ctrl+Shift+F12 | `HotkeyPreviewAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear | keys F10 -> Ctrl+Shift+F12 | `HotkeyClear=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear #2 | keys  -> Ctrl+Shift+F12 | `HotkeyClearAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear Video Layer | keys F11 -> Ctrl+Shift+F12 | `HotkeyClearVideoLayer=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear Video Layer #2 | keys  -> Ctrl+Shift+F12 | `HotkeyClearVideoLayerAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear Channel | keys F12 -> Ctrl+Shift+F12 | `HotkeyClearChannel=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Clear Channel #2 | keys  -> Ctrl+Shift+F12 | `HotkeyClearChannelAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 1 | keys Ctrl+1 -> Ctrl+Shift+F12 | `HotkeyBank1=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 1 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank1Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 2 | keys Ctrl+2 -> Ctrl+Shift+F12 | `HotkeyBank2=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 2 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank2Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 3 | keys Ctrl+3 -> Ctrl+Shift+F12 | `HotkeyBank3=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 3 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank3Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 4 | keys Ctrl+4 -> Ctrl+Shift+F12 | `HotkeyBank4=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 4 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank4Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 5 | keys Ctrl+5 -> Ctrl+Shift+F12 | `HotkeyBank5=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 5 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank5Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 6 | keys Ctrl+6 -> Ctrl+Shift+F12 | `HotkeyBank6=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 6 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank6Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 7 | keys Ctrl+7 -> Ctrl+Shift+F12 | `HotkeyBank7=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 7 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank7Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 8 | keys Ctrl+8 -> Ctrl+Shift+F12 | `HotkeyBank8=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 8 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank8Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 9 | keys Ctrl+9 -> Ctrl+Shift+F12 | `HotkeyBank9=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Trigger Bank 9 #2 | keys  -> Ctrl+Shift+F12 | `HotkeyBank9Alt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Toggle Preview Mode | keys Ctrl+P -> Ctrl+Shift+F12 | `HotkeyTogglePreview=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Toggle Preview Mode #2 | keys  -> Ctrl+Shift+F12 | `HotkeyTogglePreviewAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Toggle Autostep Mode | keys Ctrl+Shift+N -> Ctrl+Shift+F12 | `HotkeyToggleAutostep=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Toggle Autostep Mode #2 | keys  -> Ctrl+Shift+F12 | `HotkeyToggleAutostepAlt=Ctrl+Shift+F12` | dialog:hotkeyChanged | same |
| Hotkeys | Preview Modifier Key (hold) | choose Shift -> Ctrl | `PreviewModifier=Ctrl` | dialog:hotkeyChanged | same |
| Hotkeys | Fire playout hotkeys when the key is let go | toggle off -> on | `HotkeyOnRelease=true` | dialog:hotkeyChanged | same |
| Hotkeys | Esc twice clears every output (panic) | toggle off -> on | `PanicDoubleEsc=true` | dialog:hotkeyChanged | same |
| Hotkeys | Second Esc within | set 500 -> 600 | `PanicDoubleEscMs=600` |  | same |
| Preview | Show preview mode border | toggle on -> off | `ShowPreviewBorder=false` |  | same |
| Preview | Previewing a template loads it without playing it | toggle off -> on | `PreviewFreezeTemplate=true` |  | same |
| Preview | Legacy preview: server thumbnails only, nothing opened | toggle off -> on | `PreviewLegacyMode=true` |  | same |
| Preview | Stills: the real image from the media folder | toggle off -> on | `PreviewShowStills=true` |  | same |
| Preview | Movies: the clip itself, with transport controls | toggle off -> on | `PreviewShowMovies=true` |  | same |
| Preview | Start playing a video as soon as it is selected | toggle off -> on | `PreviewAutoPlayVideo=true` |  | same |
| Preview | Audio meters over the picture (decodes the clip's audio) | toggle on -> off | `PreviewAudioMeters=false` |  | same |
| Preview | Render templates in the Preview panel (needs Qt WebEngine) | not changed: disabled | | | |
| Preview | Enable OGraf graphics support (rendering needs Qt WebEngine) | toggle off -> on | `OgrafEnabled=true` |  | same |
| Audio | Clip light at | set -0.1 -> -0.6 | `MeterClipLevel=-0.6` | clip=-0.6 | same |
| Audio | Loudness standard | choose EBU R128 (-23 LUFS) -> ATSC A/85 (-24 LKFS) | `LoudnessTarget=-24.0` |  | same |
| Audio | Loudness target | set -23.0 -> -22.5 | `LoudnessTarget=-22.5` |  | same |
| Audio | Amber beyond | set 2.0 -> 2.5 | `LoudnessAmberLU=2.5` |  | same |
| Audio | Red beyond | set 5.0 -> 5.5 | `LoudnessRedLU=5.5` |  | same |
| Audio | Hold the peak on the audio meters | toggle on -> off | `MeterPeakHold=false` |  | same |
| Audio | Latch the clip light until clicked | toggle on -> off | `MeterClipIndicator=false` |  | same |
| Panels › Layout | [Saved Layouts] | not changed: unchanged | | | |
| Panels › Layout | Audio Levels | choose Fixed -> Resizable | `PanelSizeMode_AudioLevels=resizable` | event:rebuildLayout | same |
| Panels › Layout | Preview | choose Resizable -> Expanding | `PanelSizeMode_Preview=expanding` | event:rebuildLayout | same |
| Panels › Layout | Library | choose Expanding -> Fixed | `PanelSizeMode_Library=fixed` | event:rebuildLayout | same |
| Panels › Layout | Status Bar | choose Fixed -> Resizable | `PanelSizeMode_StatusBar=resizable` | event:rebuildLayout | same |
| Panels › Layout | Clock | choose Fixed -> Resizable | `PanelSizeMode_Clock=resizable` | event:rebuildLayout | same |
| Panels › Layout | Server Status | choose Fixed -> Resizable | `PanelSizeMode_ServerStatus=resizable` | event:rebuildLayout | same |
| Panels › Layout | Activity | choose Expanding -> Fixed | `PanelSizeMode_Activity=fixed` | event:rebuildLayout | same |
| Panels › Layout | Trigger Banks | choose Fixed -> Resizable | `PanelSizeMode_TriggerBanks=resizable` | event:rebuildLayout | same |
| Panels › Layout | Live | choose Resizable -> Expanding | `PanelSizeMode_Live=expanding` | event:rebuildLayout | same |
| Panels › Layout | NDI | choose Resizable -> Expanding | `PanelSizeMode_NDI=expanding` | event:rebuildLayout | same |
| Panels › Layout | Performance | choose Fixed -> Resizable | `PanelSizeMode_Performance=resizable` | event:rebuildLayout | same |
| Panels › Layout | Http Log | choose Fixed -> Resizable | `PanelSizeMode_HttpLog=resizable` | event:rebuildLayout | same |
| Panels › Layout | Google Sheets | choose Resizable -> Expanding | `PanelSizeMode_Sheets=expanding` | event:rebuildLayout | same |
| Panels › Layout | Shotbox | choose Resizable -> Expanding | `PanelSizeMode_Shotbox=expanding` | event:rebuildLayout | same |
| Panels › Layout | Inspector | choose Expanding -> Fixed | `PanelSizeMode_Inspector=fixed` | event:rebuildLayout | same |
| Panels › Layout | Simple Inspector | choose Resizable -> Expanding | `PanelSizeMode_SimpleInspector=expanding` | event:rebuildLayout | same |
| Panels › Layout | Show empty panel columns | toggle off -> on | `ShowEmptyPanels=true` | event:rebuildLayout | same |
| Panels › Layout | Show legacy panels (iNews) | toggle off -> on | `ShowLegacyPanels=true` |  | same |
| Panels | Show STEP button in Server Status | toggle on -> off | `ShowSTEPButton=false` |  | same |
| Panels | Show PVW button in Server Status | toggle on -> off | `ShowPVWButton=false` |  | same |
| Panels | Show Servers in Server Status | toggle on -> off | `ShowServers=false` |  | same |
| Panels | Show Channel Locks in Server Status | toggle on -> off | `ShowChannelLocks=false` |  | same |
| Panels | Show Channel Headers in Activity | toggle on -> off | `ShowChannelHeaders=false` |  | same |
| Panels | Show Bank Icons in Trigger Banks | toggle on -> off | `ShowBankIcons=false` |  | same |
| Panels | Show only last response in Http Log | toggle on -> off | `HttpLogLastOnly=false` |  | same |
| Panels | Show last action in statusbar | toggle off -> on | `ShowLastAction=true` |  | same |
| Panels | Mark the last item fired on each channel | toggle on -> off | `ActiveIndicatorPerChannel=false` |  | same |
| Panels | Server connect button | choose Ask before disconnecting -> Disconnect at once | `DisconnectMode=direct` |  | same |
| Panels | Activity panel grows to fill available space | toggle on -> off | `ActivityGrowMode=fit` |  | same |
| Panels | NDI Outputs | set 1 -> 2 | `NdiOutputCount=2` |  | same |
| Panels | Reconnect NDI sources on startup | toggle on -> off | `NdiRestoreOutputs=false` |  | same |
| Panels | NDI Bandwidth | choose High (Full Quality) -> Low (Reduced Quality) | `NdiBandwidth=low` |  | same |
| Panels | NDI Frame Rate Limit | choose Off (Source Rate) -> 30 fps | `NdiFpsLimit=30` |  | same |
| Panels | NDI Scaling | choose Smooth (High Quality) -> Fast (Low CPU) | `NdiScalingQuality=fast` |  | same |
| Panels | Show second clock | toggle on -> off | `ClockDualMode=false` |  | same |
| Panels | Clock Timezone 1 | choose Local -> Africa/Abidjan (GMT+0) | `ClockTimezone1=Africa/Abidjan` |  | same |
| Panels | Clock Timezone 2 | choose UTC -> Local | `ClockTimezone2=Local` |  | same |
| Panels | Time zone name under each clock | toggle on -> off | `ClockShowLabels=false` |  | same |
| Panels | One clock above the other | toggle off -> on | `ClockStacked=true` |  | same |
| Look | Color spacing | slide 1375 -> 1376 | `ChannelColorAngle=137.6` | channel-color=137.6,120,0.65,0.3 | same |
| Look | Color offset | slide 120 -> 121 | `ChannelColorOffset=121` | channel-color=137.5,121,0.65,0.3 | deliberate |
| Look | Saturation | slide 65 -> 66 | `ChannelColorSaturation=0.66` | channel-color=137.5,120,0.66,0.3 | deliberate |
| Look | Lightness | slide 30 -> 31 | `ChannelColorLightness=0.31` | channel-color=137.5,120,0.65,0.31 | deliberate |
| Look | Customize individually | toggle off -> on | `CustomizeWidgetHeaders=true` | headers=on | same |
| Servers › Server Settings | Scanner port | set 8000 -> 8001 | `ScannerPort=8001` |  | same |
| Servers › Server Settings | Server releases from | type  -> http://example.test/changed | `ServerReleasesUrl=http://example.test/changed` |  | same |
| Servers › Server Settings | Nightly builds from | type  -> http://example.test/changed | `ServerNightliesUrl=http://example.test/changed` |  | same |
| Servers › Server Settings | Tell me about new stable server releases | toggle on -> off | `ServerReleaseCheck=false` |  | same |
| Control › Live Stream | Quality | set 75 -> 76 | `StreamQuality=24` |  | same |
| Control › Live Stream | Player log level | choose Disable -> Info | `LogLevel=0` |  | same |
| Control › Live Stream | Disable audio in live stream | toggle on -> off | `DisableAudioInStream=false` |  | same |
| Control › Live Stream | Port | type 9250 -> 9251 | `StreamPort=9251` |  | same |
| Control › Live Stream | Network cache | set 300 -> 400 | `NetworkCache=400` |  | same |
| Control › Live Stream | Parameters | type  -> Changed text | `StreamParameters=Changed text` |  | same |
| Control › Live Stream | Try | choose Default -> Original (up to build 317) | `StreamParameters=-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency -...` |  | same |
| Control › GPI | GPI Input 1 | choose Stop -> Play | `GpiPort-{Id=1,RisingEdge=1,Action=Stop} GpiPort+{Id=1,RisingEdge=1,Action=Play}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 2 | choose Play -> Play Now | `GpiPort-{Id=2,RisingEdge=1,Action=Play} GpiPort+{Id=2,RisingEdge=1,Action=Play Now}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 3 | choose Play Now -> Pause / Resume | `GpiPort-{Id=3,RisingEdge=1,Action=Play Now} GpiPort+{Id=3,RisingEdge=1,Action=Pause / R...` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 4 | choose Pause / Resume -> Load | `GpiPort-{Id=4,RisingEdge=1,Action=Pause / Resume} GpiPort+{Id=4,RisingEdge=1,Action=Load}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 5 | choose Load -> Next | `GpiPort-{Id=5,RisingEdge=1,Action=Load} GpiPort+{Id=5,RisingEdge=1,Action=Next}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 6 | choose Next -> Update | `GpiPort-{Id=6,RisingEdge=1,Action=Next} GpiPort+{Id=6,RisingEdge=1,Action=Update}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 7 | choose Update -> Invoke | `GpiPort-{Id=7,RisingEdge=1,Action=Update} GpiPort+{Id=7,RisingEdge=1,Action=Invoke}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 8 | choose Invoke -> Preview | `GpiPort-{Id=8,RisingEdge=1,Action=Invoke} GpiPort+{Id=8,RisingEdge=1,Action=Preview}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 1 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=1,RisingEdge=1,Action=Stop} GpiPort+{Id=1,RisingEdge=0,Action=Stop}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 2 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=2,RisingEdge=1,Action=Play} GpiPort+{Id=2,RisingEdge=0,Action=Play}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 3 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=3,RisingEdge=1,Action=Play Now} GpiPort+{Id=3,RisingEdge=0,Action=Play Now}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 4 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=4,RisingEdge=1,Action=Pause / Resume} GpiPort+{Id=4,RisingEdge=0,Action=Pau...` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 5 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=5,RisingEdge=1,Action=Load} GpiPort+{Id=5,RisingEdge=0,Action=Load}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 6 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=6,RisingEdge=1,Action=Next} GpiPort+{Id=6,RisingEdge=0,Action=Next}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 7 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=7,RisingEdge=1,Action=Update} GpiPort+{Id=7,RisingEdge=0,Action=Update}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Input 8 #2 | choose Rising Edge -> Falling Edge | `GpiPort-{Id=8,RisingEdge=1,Action=Invoke} GpiPort+{Id=8,RisingEdge=0,Action=Invoke}` | dialog:gpiBindingChanged | same |
| Control › GPI | GPI Output 3 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=3,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=3,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 8 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=8,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=8,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 2 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=2,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=2,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 1 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=1,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=1,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 6 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=6,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=6,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 7 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=7,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=7,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 5 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=5,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=5,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | GPI Output 4 | choose Rising Edge -> Falling Edge | `GpoPort-{Id=4,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=4,RisingEdge=0,PulseLengt...` |  | same |
| Control › GPI | Pulse Length | set 100 -> 101 | `GpoPort-{Id=1,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=1,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #2 | set 100 -> 101 | `GpoPort-{Id=2,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=2,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #3 | set 100 -> 101 | `GpoPort-{Id=3,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=3,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #4 | set 100 -> 101 | `GpoPort-{Id=4,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=4,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #5 | set 100 -> 101 | `GpoPort-{Id=5,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=5,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #6 | set 100 -> 101 | `GpoPort-{Id=6,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=6,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #7 | set 100 -> 101 | `GpoPort-{Id=7,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=7,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Pulse Length #8 | set 100 -> 101 | `GpoPort-{Id=8,RisingEdge=1,PulseLengthMillis=100} GpoPort+{Id=8,RisingEdge=1,PulseLengt...` |  | same |
| Control › GPI | Baud Rate | choose 115200 -> 9600 | `GpiBaudRate=9600` |  | same |
| Control › GPI | Serial Port | type COM1 -> Changed text | `GpiSerialPort=Changed text` |  | same |
| Control › OSC | UDP Port | type 6250 -> 6251 | `OscMonitorPort=6251` |  | same |
| Control › OSC | Enable OSC Control | toggle on -> off | `EnableOscInputControl=false` |  | same |
| Control › OSC | UDP Port #2 | type 3250 -> 3251 | `OscControlPort=3251` |  | same |
| Control › OSC | Enable OSC Monitor | toggle on -> off | `EnableOscInputMonitor=false` |  | same |
| Control › OSC | Enable OSC Control through Web Socket | toggle on -> off | `EnableOscInputWebSocket=false` |  | same |
| Control › OSC | Web Socket Port | type 4250 -> 4251 | `OscWebSocketPort=4251` |  | same |
| Sharing › Sheets | Service URL | type  -> http://example.test/changed | `SheetsCacheUrl=http://example.test/changed` |  | same |
| Sharing › Sheets | Reads per minute | set 60 -> 61 | `SheetsQuotaPerMinute=61` |  | same |
| Sharing › Sheets | Serve the sheet cache from this client | toggle off -> on | `SheetsHostCache=true` | cache-server=running | same |
| Sharing › Sheets | Port | set 3000 -> 3001 | `SheetsHostCachePort=3001` |  | same |
| Sharing › Sheets | Cache folder | type  -> Changed text | `SheetsCacheDirectory=Changed text` |  | same |
| Sharing › Sheets | Bypass — answer nothing, keep writing | toggle off -> on | `SheetsCacheBypass=true` |  | same |
| Sharing › Sheets | Treat a tab as stale after | set 30 -> 31 | `SheetsWarmStaleSeconds=31` |  | same |
| Sharing › Sheets | Space refreshes by | set 1500 -> 1600 | `SheetsWarmSpacingMs=1600` |  | same |
| Sharing › Sheets | Report to URL | type  -> Changed text | `SheetsStrainReportUrl=Changed text` |  | same |
| Sharing › Templates | Let a dev machine install template packs on this client | toggle off -> on | `TemplatePushEnabled=true` | cache-server=running | same |
| Sharing › Templates | Token | type  -> Changed text | `TemplatePushToken=Changed text` |  | same |
| Sharing › Templates | Install into | type  -> Changed text | `TemplatePushPath=Changed text` |  | same |
| Sharing › Templates | Check for new template packs | toggle off -> on | `RelayEnabled=true` |  | same |
| Sharing › Templates | Source | type  -> http://example.test/changed | `RelayUrl=http://example.test/changed` |  | same |
| Sharing › Templates | Token #2 | type  -> Changed text | `RelayToken=Changed text` |  | same |
| Sharing › Templates | Check every | set 15 -> 16 | `RelayPollMinutes=16` |  | same |
| Sharing › Templates | Files per check | set 500 -> 501 | `RelayFilesPerPoll=501` |  | same |
| Sharing › Templates | GitHub API | type  -> http://example.test/changed | `RelayGitHubApi=http://example.test/changed` |  | same |
| Sharing › Templates | Ignore what this machine is assigned and use the list above | toggle off -> on | `RelayPacksLocal=true` |  | same |
| Sharing › Templates | This client is a master: it may push its own template edits to the source | toggle off -> on | `RelayMaster=true` |  | same |
| Sharing › Templates | Write token | type  -> Changed text | `RelayPushToken=Changed text` |  | same |
| Sharing › Templates | Report to | type  -> Changed text | `RelayCheckInUrl=Changed text` |  | same |
| Sharing › Templates | Download token | type  -> Changed text | `RelayCheckInToken=Changed text` |  | same |
| Sharing › Templates | Report at least every | set 720 -> 721 | `RelayCheckInHeartbeat=721` |  | same |
| Sharing › Templates | Update source | not changed: unchanged | | | |
| Sharing › Templates | Update token | type  -> Changed text | `UpdateToken=Changed text` |  | same |
| Sharing › Live Run Sheet | Serve a live run sheet on the network | toggle off -> on | `LiveRunSheet=true` | cache-server=running | same |
| Sharing › Live Run Sheet | Countdown amber at | set 30 -> 31 | `RunSheetAmberSeconds=31` |  | same |
| Sharing › Live Run Sheet | Countdown red at | set 10 -> 11 | `RunSheetRedSeconds=11` |  | same |
| Sharing › Live Run Sheet | Run sheet token | type  -> Changed text | `LiveRunSheetToken=Changed text` |  | same |
| Sharing › Live Run Sheet | Web server listens on | choose Every network -> This machine only (127.0.0.1) | `WebServerAddress=127.0.0.1` |  | same |
| Simple Mode | [Saved Layouts] | not changed: unchanged | | | |
| Simple Mode | Show play/stop controls on buttons | toggle on -> off | `SimpleModeShowPlayStop=false` | event:rebuildLayout | same |
| Simple Mode | Show preview (PVW) control on buttons | toggle on -> off | `SimpleModeShowPreview=false` | event:rebuildLayout | same |

## Who reads each setting

Writing the right row is half the job; something has to read it. `tools/settings-readers.py
<casparcg-client>` lists, for every key the original's Settings dialog writes, the C++ files that
read it (outside the dialog and tests) and the Rust crates that read it (outside caspar-panel-settings
and tests). `--check` exits 1 on gaps.

| Setting | Read in the original | Read in the port | |
|---|---|---|---|
| `ActiveIndicatorPerChannel` | Widgets/Rundown/RundownTreeWidget.cpp, Widgets/SimpleModeWidget.cpp | caspar-onair, caspar-ops, caspar-ui | read in both |
| `ActivityGrowMode` | - | - | neither |
| `AllowShellCommands` | Widgets/Inspector/InspectorShellCommandWidget.cpp, Widgets/Rundown/RundownShellCommandWidget.cpp | caspar-onair, caspar-panel-inspector, caspar-ui | read in both |
| `AsRunDays` | Widgets/AsRunLogWriter.cpp | caspar-ops | read in both |
| `AsRunFolder` | Widgets/AsRunLogWriter.cpp | caspar-ops | read in both |
| `AutoRefreshLibrary` | Core/LibraryManager.cpp | caspar-core, caspar-perf-gates, caspar-soak | read in both |
| `AutoSaveEnabled` | Widgets/Rundown/RundownWidget.cpp | caspar-rundown-io | read in both |
| `AutoSaveMinutes` | Widgets/Rundown/RundownWidget.cpp | caspar-rundown-io | read in both |
| `ChannelColorAngle` | Widgets/AppearanceSettings.cpp | caspar-ui | read in both |
| `ChannelColorLightness` | Widgets/AppearanceSettings.cpp | caspar-ui | read in both |
| `ChannelColorOffset` | Widgets/AppearanceSettings.cpp | caspar-ui | read in both |
| `ChannelColorSaturation` | Widgets/AppearanceSettings.cpp | caspar-ui | read in both |
| `ClockDualMode` | Widgets/ClockWidget.cpp | caspar-ui | read in both |
| `ClockShowLabels` | Widgets/ClockWidget.cpp | caspar-ui | read in both |
| `ClockStacked` | Widgets/ClockWidget.cpp | caspar-ui | read in both |
| `ClockTimezone1` | Widgets/ClockWidget.cpp | caspar-panel-status, caspar-ui | read in both |
| `ClockTimezone2` | Widgets/ClockWidget.cpp | caspar-panel-status, caspar-ui | read in both |
| `CustomizeWidgetHeaders` | Shell/Main.cpp, Widgets/AppearanceSettings.cpp | caspar-ui | read in both |
| `DelayType` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/Rundown/RundownWidgetHelper.h, Widgets/Utils/ItemScheduler.cpp | caspar-common, caspar-onair, caspar-panel-inspector, caspar-ui | read in both |
| `DisableAudioInStream` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `DisableInAndOutPoints` | Widgets/OscTimeWidget.cpp | caspar-ui | read in both |
| `DisconnectMode` | Widgets/ServerStatusPanelWidget.cpp | caspar-ui | read in both |
| `DurationFormat` | Widgets/Rundown/RundownWidgetHelper.h | caspar-common, caspar-ui | read in both |
| `DurationUnit` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/Rundown/RundownStillWidget.cpp, Widgets/Rundown/RundownWidgetHelper.h, Widgets/Utils/ItemScheduler.cpp | caspar-common, caspar-onair, caspar-panel-inspector, caspar-ui | read in both |
| `EnableOscInputControl` | Core/OscDeviceManager.cpp, Widgets/Inspector/InspectorGroupWidget.cpp, Widgets/Inspector/InspectorMovieWidget.cpp, Widgets/Inspector/InspectorStillWidget.cpp | caspar-core, caspar-panel-inspector, caspar-perf-gates | read in both |
| `EnableOscInputMonitor` | Core/OscDeviceManager.cpp | caspar-core, caspar-perf-gates | read in both |
| `EnableOscInputWebSocket` | Core/OscWebSocketManager.cpp | caspar-core | read in both |
| `FontSize` | Shell/Main.cpp | caspar-ui | read in both |
| `FrozenAlarmSeconds` | Widgets/Rundown/RundownMovieWidget.cpp | caspar-onair | read in both |
| `GatewayRecheckSeconds` | Widgets/Rundown/RundownAutoPlayGatewayWidget.cpp, Widgets/Rundown/RundownCommandGatewayWidget.cpp, Widgets/Rundown/RundownFocusGatewayWidget.cpp | caspar-ui | read in both |
| `GpiBaudRate` | Core/GpiManager.cpp | caspar-core | read in both |
| `GpiSerialPort` | Core/GpiManager.cpp | caspar-core, caspar-soak | read in both |
| `HotkeyBank1` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank1Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank2` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank2Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank3` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank3Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank4` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank4Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank5` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank5Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank6` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank6Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank7` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank7Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank8` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank8Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank9` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyBank9Alt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClear` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClearAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClearChannel` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClearChannelAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClearVideoLayer` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyClearVideoLayerAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyInvoke` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyInvokeAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyLoad` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyLoadAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyNext` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyNextAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyOnRelease` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPauseResume` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPauseResumeAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPlay` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPlayAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPlayNow` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPlayNowAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPreview` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyPreviewAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyStop` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyStopAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyToggleAutostep` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyToggleAutostepAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyTogglePreview` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyTogglePreviewAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyUpdate` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HotkeyUpdateAlt` | Widgets/Inspector/InspectorOutputWidget.cpp, Widgets/MainWindow.cpp, Widgets/MainWindow.h | caspar-docs, caspar-panel-inspector, caspar-ui | read in both |
| `HttpLogLastOnly` | Widgets/HttpResponsePanelWidget.cpp | caspar-ui | read in both |
| `KeepAwake` | Widgets/KeepAwake.cpp | caspar-ops | read in both |
| `LiveRunSheet` | Widgets/LiveRunSheet.cpp | caspar-sheets, caspar-ui | read in both |
| `LiveRunSheetToken` | Widgets/PresenterOutputDialog.cpp, Widgets/SheetCacheServer.cpp | caspar-preview, caspar-sheets | read in both |
| `LogDays` | Shell/Main.cpp | caspar-ui | read in both |
| `LogLevel` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `LoudnessAmberLU` | Widgets/LoudnessReadout.cpp | caspar-preview | read in both |
| `LoudnessRedLU` | Widgets/LoudnessReadout.cpp | caspar-preview | read in both |
| `LoudnessTarget` | Widgets/LoudnessReadout.cpp | caspar-preview | read in both |
| `MarkUsedItems` | Widgets/Rundown/RundownWidgetHelper.h | caspar-onair, caspar-ui | read in both |
| `MeterClipIndicator` | Widgets/AudioMeterWidget.cpp | caspar-preview | read in both |
| `MeterClipLevel` | Widgets/MainWindow.cpp | caspar-ui | read in both |
| `MeterPeakHold` | Widgets/AudioMeterWidget.cpp | caspar-preview | read in both |
| `NdiBandwidth` | Widgets/NdiPanelWidget.cpp | caspar-panel-ndi | read in both |
| `NdiFpsLimit` | Widgets/NdiPanelWidget.cpp | caspar-panel-ndi | read in both |
| `NdiOutputCount` | Widgets/NdiPanelWidget.cpp | caspar-panel-ndi | read in both |
| `NdiRestoreOutputs` | Widgets/NdiPanelWidget.cpp | caspar-panel-ndi | read in both |
| `NdiScalingQuality` | Widgets/NdiPanelWidget.cpp | caspar-panel-ndi | read in both |
| `NetworkCache` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `OgrafEnabled` | Widgets/Inspector/InspectorTemplateWidget.cpp, Widgets/Library/LibraryWidget.cpp, Widgets/PreviewWidget.cpp | caspar-panel-library, caspar-preview, caspar-ui | read in both |
| `OscControlPort` | Core/OscDeviceManager.cpp | caspar-core, caspar-soak | read in both |
| `OscMonitorPort` | Core/OscDeviceManager.cpp | caspar-core, caspar-soak | read in both |
| `OscRefreshRate` | Core/OscDeviceManager.cpp | caspar-core | read in both |
| `OscWebSocketPort` | Core/OscWebSocketManager.cpp | caspar-core, caspar-soak | read in both |
| `PanelSizeMode_Activity` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_AudioLevels` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Clock` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_HttpLog` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Inspector` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Library` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Live` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_NDI` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Performance` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Preview` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_ServerStatus` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Sheets` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_Shotbox` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_SimpleInspector` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_StatusBar` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanelSizeMode_TriggerBanks` | Common/LayoutPreset.h, Widgets/MainWindow.cpp, Widgets/PanelHelper.h | caspar-common, caspar-settings, caspar-ui | read in both |
| `PanicDoubleEsc` | Widgets/MainWindow.cpp | caspar-ui | read in both |
| `PanicDoubleEscMs` | Widgets/MainWindow.cpp | caspar-ui | read in both |
| `PreviewAudioMeters` | Widgets/PreviewWidget.cpp | caspar-preview, caspar-ui | read in both |
| `PreviewAutoPlayVideo` | Widgets/PreviewWidget.cpp | caspar-preview, caspar-ui | read in both |
| `PreviewFreezeTemplate` | Widgets/Rundown/RundownTemplateWidget.cpp | caspar-onair | read in both |
| `PreviewLegacyMode` | Widgets/PreviewWidget.cpp | caspar-preview, caspar-ui | read in both |
| `PreviewModifier` | Widgets/MainWindow.cpp, Widgets/Rundown/RundownTreeWidget.cpp, Widgets/ShotboxPanelWidget.cpp | caspar-ops, caspar-ui | read in both |
| `PreviewShowMovies` | Widgets/PreviewWidget.cpp | caspar-preview, caspar-ui | read in both |
| `PreviewShowStills` | Widgets/PreviewWidget.cpp | caspar-preview, caspar-ui | read in both |
| `ReferencePictureSource` | Widgets/ReferenceCapture.cpp | caspar-preview, caspar-ui | read in both |
| `RelayCheckInHeartbeat` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayCheckInToken` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayCheckInUrl` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayEnabled` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayFilesPerPoll` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayGitHubApi` | Widgets/RelayClient.cpp, Widgets/UpdateDialog.cpp | caspar-sheets, caspar-updater | read in both |
| `RelayMaster` | Widgets/RepoPublisher.cpp | caspar-ui, caspar-updater | read in both |
| `RelayPacksLocal` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayPollMinutes` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayPushToken` | Widgets/RepoPublisher.cpp | caspar-updater | read in both |
| `RelayToken` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RelayUrl` | Widgets/RelayClient.cpp | caspar-sheets | read in both |
| `RepositoryPort` | - | - | neither |
| `ReverseOscTime` | Widgets/Rundown/RundownWidgetHelper.h | caspar-ui | read in both |
| `RunSheetAmberSeconds` | Widgets/LiveRunSheet.cpp | caspar-sheets | read in both |
| `RunSheetRedSeconds` | Widgets/LiveRunSheet.cpp | caspar-sheets | read in both |
| `RundownRepository` | Widgets/Rundown/OpenRundownFromUrlDialog.cpp | caspar-rundown-tabs, caspar-ui | read in both |
| `RundownVersionsKept` | Widgets/RundownVersionsDialog.cpp | caspar-ops, caspar-rundown-io | read in both |
| `ScannerPort` | Widgets/ServerConfigFile.cpp | caspar-ui | read in both |
| `ServerNightliesUrl` | Widgets/ServerReleaseWatcher.cpp | caspar-updater | read in both |
| `ServerReleaseCheck` | Widgets/ServerReleaseWatcher.cpp | caspar-updater | read in both |
| `ServerReleasesUrl` | Widgets/ServerReleaseWatcher.cpp | caspar-updater | read in both |
| `SheetsCacheBypass` | Widgets/SheetCacheServer.cpp | caspar-sheets | read in both |
| `SheetsCacheDirectory` | Widgets/SheetCacheServer.cpp | caspar-sheets | read in both |
| `SheetsCacheUrl` | Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `SheetsHostCache` | Widgets/SheetCacheServer.cpp, Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `SheetsHostCachePort` | Widgets/SheetCacheServer.cpp, Widgets/SheetDataResolver.cpp | caspar-sheets, caspar-ui | read in both |
| `SheetsQuotaPerMinute` | Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `SheetsStrainReportUrl` | Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `SheetsWarmSpacingMs` | Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `SheetsWarmStaleSeconds` | Widgets/SheetDataResolver.cpp | caspar-sheets | read in both |
| `ShowBankIcons` | Widgets/TriggerBanksPanelWidget.cpp | caspar-ops | read in both |
| `ShowChannelHeaders` | Widgets/ActivityPanelWidget.cpp | caspar-ui | read in both |
| `ShowChannelLocks` | Widgets/ServerStatusPanelWidget.cpp | caspar-ui | read in both |
| `ShowEmptyPanels` | Common/LayoutPreset.h, Widgets/MainWindow.cpp | caspar-common, caspar-settings, caspar-ui | read in both |
| `ShowLastAction` | Widgets/Rundown/RundownTreeWidget.cpp | caspar-onair, caspar-ui | read in both |
| `ShowLegacyPanels` | Widgets/LayoutEditorWidget.cpp | - | gap (waived: read by the Settings window's own layout editor in both (LayoutEditorWidget / layout_editor.rs)) |
| `ShowPVWButton` | Widgets/ServerStatusPanelWidget.cpp | caspar-ui | read in both |
| `ShowPreviewBorder` | Widgets/MainWindow.cpp | caspar-ui | read in both |
| `ShowSTEPButton` | Widgets/ServerStatusPanelWidget.cpp | caspar-ui | read in both |
| `ShowServers` | Widgets/ServerStatusPanelWidget.cpp | caspar-ui | read in both |
| `ShowThumbnailTooltip` | Widgets/Rundown/RundownWidgetHelper.h | - | gap (waived: the original reads it only for the rows' thumbnail label, which is hidden and never shown (setThumbnail returns early), so it changes nothing there either) |
| `SimpleLayoutColumnOrder` | Common/LayoutPreset.h | caspar-common, caspar-settings | read in both |
| `SimpleLayoutPanel1` | Common/LayoutPreset.h | caspar-common, caspar-settings | read in both |
| `SimpleLayoutPanel2` | Common/LayoutPreset.h | caspar-common, caspar-settings | read in both |
| `SimpleLayoutPanel3` | Common/LayoutPreset.h | caspar-common, caspar-settings | read in both |
| `SimpleLayoutPanel4` | Common/LayoutPreset.h | caspar-common, caspar-settings | read in both |
| `SimpleModeShowPlayStop` | Common/LayoutPreset.h, Widgets/SimpleModeWidget.cpp | caspar-common, caspar-ops, caspar-settings | read in both |
| `SimpleModeShowPreview` | Common/LayoutPreset.h, Widgets/SimpleModeWidget.cpp | caspar-common, caspar-ops, caspar-settings | read in both |
| `StartFullscreen` | Shell/Main.cpp | caspar-ui | read in both |
| `StoreThumbnailsInDatabase` | Core/LibraryManager.cpp | caspar-core | read in both |
| `StreamParameters` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `StreamPort` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `StreamQuality` | Widgets/LiveWidget.cpp | caspar-preview | read in both |
| `TemplatePushEnabled` | Widgets/TemplateInstaller.cpp | caspar-ops, caspar-ui | read in both |
| `TemplatePushPath` | Widgets/TemplateInstaller.cpp | caspar-ops | read in both |
| `TemplatePushToken` | Widgets/TemplateInstaller.cpp | caspar-ops | read in both |
| `Theme` | Shell/Main.cpp, Widgets/Rundown/RundownTreeBaseWidget.cpp | caspar-ui | read in both |
| `UndoHistoryLimit` | Widgets/Rundown/RundownTreeBaseWidget.cpp | caspar-ui | read in both |
| `UpdateSource` | Widgets/UpdateDialog.cpp | caspar-updater | read in both |
| `UpdateToken` | Widgets/UpdateDialog.cpp | caspar-updater | read in both |
| `UseDropFrameNotation` | Widgets/DurationWidget.cpp, Widgets/Library/LibraryWidget.cpp, Widgets/OscTimeWidget.cpp, Widgets/Rundown/RundownGroupWidget.cpp | caspar-panel-library, caspar-ui | read in both |
| `UseFreezeOnLoad` | Widgets/Rundown/RundownWidgetHelper.h | caspar-commands | read in both |
| `WarnMissingMedia` | Widgets/Rundown/MissingMediaScanner.cpp | caspar-ui | read in both |
| `WatchFolderSeconds` | Widgets/WatchFolders.cpp | caspar-ops | read in both |
| `WebServerAddress` | Widgets/SheetCacheServer.cpp | caspar-sheets | read in both |

195 settings; 0 read in the original and nowhere in the port: none

### The five settings nothing read (closed)

The first pass of this audit found five settings the port wrote but never read. Each is now
read as the original reads it:

| Setting | What the original does with it | Rust |
|---|---|---|
| `ReverseOscTime` | a playing clip's row time counts down (time left) instead of up | `CoreRundownVm::movie_progress` feeds caspar-panel-status's `OscTime` from the on-air engine's movie progress and picks remaining or elapsed; the row draws it (it drew nothing before: no row ever had a time display in the window) |
| `DisableInAndOutPoints` | the row's in and out points are hidden | the same `OscTime`, made with the setting; like the original, a row's display keeps the value it was made with until it stops |
| `GatewayRecheckSeconds` | a gateway entrance with a time condition rebuilds its exit buttons every N seconds (1-3600, else 30) | `shown_exit` in rundown_vm.rs keeps the highlighted exit until N seconds pass or the exits, the chosen exit or the condition switch change (Rust used to re-evaluate every frame). Playout is unchanged: taking the gateway always uses the time of day, in both |
| `WarnMissingMedia` | `MissingMediaScanner` is skipped when off | the missing-media scan (item 194, PR #218) reads it |
| `ShowThumbnailTooltip` | read only for the row's thumbnail label, which the original hides and never shows (`setThumbnail` returns early) | nothing to do: it changes nothing in the original either; waived in `tools/settings-readers.py` |

### Findings in the C++ client

- `ActivityGrowMode` and `RepositoryPort` are written by the Settings dialog and read nowhere in
  the client. Rust writes them the same way (kept for round-trips).
- The Look sliders quantise the channel colour angle live (see above).
- Several C++ slots write only while the dialog is visible (`isVisible()` guards, for example on the GPI
  tab and the library refresh interval), so code that sets those fields before `show()` writes nothing.
- `DatabaseManager` caches the Configuration table after the first read; anything that writes the
  table outside it (tools, another process) is not seen until restart.

## Not covered

- Colour pickers (`QColorDialog`): the oracle cannot drive the native picker; the stored formats are
  covered by the settings and db differentials.
- Add/remove buttons for servers, OSC outputs, devices, and Restore Default Hotkeys, Reset Section,
  Cancel. The server/OSC dialogs are in `docs/parity` visual checks (item 185) and the db differential.
