#!/usr/bin/env python3
"""Applies the C++ fixes nick decided on to a checkout of the C++ client.

    python3 oracle/decided_fixes/apply.py /path/to/casparcg-client

nick answered the questions in docs/decisions-for-nick.md with "fix both" for
some of them: the Rust client already behaves the fixed way, and the C++
client is to be fixed the same way. Until that lands on the C++ client's
main branch, every oracle build applies these edits first, so the golden
files describe the fixed C++ client and the Rust tests compare against it.

Each edit is idempotent: a file that already has the fix (because it was
applied before, or because the C++ client was fixed upstream) is left alone.
An edit whose original text is not found and whose fix is not there either
stops the script, so a changed C++ file is noticed rather than skipped.

This edits the checkout in place; use a scratch clone (the nightly does).
The same edits are the reference for fixing the C++ client itself.
"""
import pathlib
import sys

client = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "")
src = client / "src"
if not src.is_dir():
    sys.exit("usage: apply.py /path/to/casparcg-client")


def edit(path, old, new, count=None, question=""):
    file = src / path
    raw = file.read_bytes().decode("utf-8")
    # Some of the C++ files have Windows line ends; keep whichever they have.
    crlf = "\r\n" in raw
    text = raw.replace("\r\n", "\n")
    # The fixed text can be in the file already for other reasons (Q4a's new
    # line is what the item's own server is sent), and the original text can
    # be part of the fixed one (Q2a): so the original counts only where it is
    # not inside a fixed occurrence.
    mark = "\0decided-fix\0"
    masked = text.replace(new, mark)
    n = masked.count(old)
    if n:
        if count is not None and n != count:
            sys.exit(f"{path}: expected {count} of {old!r}, found {n} ({question})")
        text = masked.replace(old, new).replace(mark, new)
        if crlf:
            text = text.replace("\n", "\r\n")
        file.write_bytes(text.encode("utf-8"))
        print(f"fixed  {path} ({question})")
    elif new in text:
        print(f"has it {path} ({question})")
    else:
        sys.exit(f"{path}: neither the original nor the fixed text was found ({question})")


def add(path, text, question=""):
    """A file the fixes add."""
    file = src / path
    if file.exists():
        if file.read_text(encoding="utf-8").replace("\r\n", "\n") != text:
            sys.exit(f"{path}: is there already and differs ({question})")
        print(f"has it {path} ({question})")
        return
    file.write_text(text, encoding="utf-8", newline="\n")
    print(f"added  {path} ({question})")


def take(path, function, question="118"):
    """`LayerTake` at the top of what `function` does on each connected device."""
    file = src / path
    raw = file.read_bytes().decode("utf-8")
    crlf = "\r\n" in raw
    text = raw.replace("\r\n", "\n")
    start = text.index(f"void {function}\n{{\n")
    end = text.index("\n}\n", start)
    body = text[start:end]
    if "LayerTake take(" in body:
        print(f"has it {path} ({question})")
        return
    for device in ["device", "deviceShadow"]:
        pad = "    " if device == "device" else "        "
        head = f"{pad}if ({device} != NULL && {device}->isConnected())\n{pad}{{\n"
        if body.count(head) != 1:
            sys.exit(f"{path}: no {device} in {function} ({question})")
        body = body.replace(
            head,
            f"{head}{pad}    LayerTake take(*{device}, this->command.getChannel(), "
            f"this->command.getVideolayer());\n",
        )
    text = text[:start] + body + text[end:]
    if crlf:
        text = text.replace("\n", "\r\n")
    file.write_bytes(text.encode("utf-8"))
    print(f"fixed  {path} ({question})")


# Q2a (known issue 29): reading template data / HTTP rows replaces the rows a
# command has, so a clone-group sync no longer repeats them.
for name, element in [
    ("TemplateCommand.cpp", "templatedata"),
    ("HttpGetCommand.cpp", "httpdata"),
    ("HttpPostCommand.cpp", "httpdata"),
]:
    edit(
        f"Core/Commands/{name}",
        f'    if (pt.count(L"{element}") > 0)\n',
        f'    this->models.clear();\n    if (pt.count(L"{element}") > 0)\n',
        count=1,
        question="Q2a",
    )

# Q2a, with it: Paste Item Properties (No Data) keeps an HTTP item's own
# key/value rows as it keeps a template's data, now that reading replaces them.
edit(
    "Widgets/Rundown/RundownTreeBaseWidget.cpp",
    """                widget->getCommand()->readProperties(parentValue.second);

                // Restore template data models so variables are preserved.
                if (templateCmd != nullptr)
                    templateCmd->setTemplateDataModels(savedModels);""",
    """                HttpGetCommand* httpGetCmd = dynamic_cast<HttpGetCommand*>(widget->getCommand());
                HttpPostCommand* httpPostCmd = dynamic_cast<HttpPostCommand*>(widget->getCommand());
                QList<KeyValueModel> savedHttpModels;
                if (httpGetCmd != nullptr)
                    savedHttpModels = httpGetCmd->getHttpDataModels();
                if (httpPostCmd != nullptr)
                    savedHttpModels = httpPostCmd->getHttpDataModels();

                widget->getCommand()->readProperties(parentValue.second);

                // Restore template data models so variables are preserved.
                if (templateCmd != nullptr)
                    templateCmd->setTemplateDataModels(savedModels);
                if (httpGetCmd != nullptr)
                    httpGetCmd->setHttpDataModels(savedHttpModels);
                if (httpPostCmd != nullptr)
                    httpPostCmd->setHttpDataModels(savedHttpModels);""",
    count=1,
    question="Q2a",
)
edit(
    "Widgets/Rundown/RundownTreeBaseWidget.cpp",
    '#include "Commands/TemplateCommand.h"\n',
    '#include "Commands/TemplateCommand.h"\n#include "Commands/HttpGetCommand.h"\n#include "Commands/HttpPostCommand.h"\n',
    count=1,
    question="Q2a",
)

# Q4a (known issue 17): Clip and Crop send shadows the transition duration.
for name in ["RundownClipWidget.cpp", "RundownCropWidget.cpp"]:
    edit(
        f"Widgets/Rundown/{name}",
        "this->command.getDuration(), this->command.getTween(), this->command.getDefer());",
        "this->command.getTransitionDuration(), this->command.getTween(), this->command.getDefer());",
        count=2,
        question="Q4a",
    )

# Q4b (known issue 8): Grid's clear reaches the shadows.
edit(
    "Widgets/Rundown/RundownGridWidget.cpp",
    """        if (deviceShadow != NULL && deviceShadow->isConnected())
        {
            for (int i = 1; i <= this->command.getGrid() * this->command.getGrid(); i++)
                device->clearMixerVideolayer(this->command.getChannel(), i);""",
    """        if (deviceShadow != NULL && deviceShadow->isConnected())
        {
            for (int i = 1; i <= this->command.getGrid() * this->command.getGrid(); i++)
                deviceShadow->clearMixerVideolayer(this->command.getChannel(), i);""",
    count=1,
    question="Q4b",
)

# Q4c: Commit's preview sends each shadow its own preview channel.
edit(
    "Widgets/Rundown/RundownCommitWidget.cpp",
    "                deviceShadow->setCommit(deviceModel->getPreviewChannel());",
    "                deviceShadow->setCommit(model.getPreviewChannel());",
    count=1,
    question="Q4c",
)

# Q7 (known issue 46): a time in the skipped spring hour fires at the end of
# the gap. QDateTime(date, time) is invalid there; the first moment after
# the gap is the time zone's transition.
edit(
    "Common/TimeTriggerRules.h",
    """    // The next moment `at` comes round, from `now`: today, or tomorrow when it
    // has gone by today.
    inline QDateTime next(const QTime& at, const QDateTime& now)
    {
        QDateTime candidate(now.date(), at);
        if (candidate <= now)
            candidate = candidate.addDays(1);
        return candidate;
    }
""",
    """    // The moment a wall-clock time names on a day; a time in the hour the
    // clock skips is the end of that gap (03:00 on the spring night).
    inline QDateTime onDay(const QDate& date, const QTime& at)
    {
        const QDateTime moment(date, at);
        // Qt 6.4-6.6 make a time in the gap invalid; 6.7 and later move it
        // on by the gap's length (02:30 becomes 03:30).
        if (moment.isValid() && moment.date() == date && moment.time() == at)
            return moment;
        const QTimeZone zone = QTimeZone::systemTimeZone();
        const QTimeZone::OffsetData change =
            zone.nextTransition(QDateTime(date.addDays(-1), QTime(12, 0)));
        return change.atUtc.isValid() ? change.atUtc.toLocalTime() : moment;
    }

    // The next moment `at` comes round, from `now`: today, or tomorrow when it
    // has gone by today.
    inline QDateTime next(const QTime& at, const QDateTime& now)
    {
        QDateTime candidate = onDay(now.date(), at);
        if (candidate <= now)
            candidate = onDay(now.date().addDays(1), at);
        return candidate;
    }
""",
    count=1,
    question="Q7",
)
edit(
    "Common/TimeTriggerRules.h",
    """        QDateTime moment(lastLook.date(), at);
        if (moment <= lastLook)
            moment = moment.addDays(1);
        return moment <= now;""",
    """        QDateTime moment = onDay(lastLook.date(), at);
        if (moment <= lastLook)
            moment = onDay(lastLook.date().addDays(1), at);
        return moment <= now;""",
    count=1,
    question="Q7",
)
edit(
    "Common/TimeTriggerRules.h",
    "#include <QtCore/QTime>\n",
    "#include <QtCore/QTime>\n#include <QtCore/QTimeZone>\n",
    count=1,
    question="Q7",
)

# Q12 (known issue 59): an unset DurationUnit is milliseconds everywhere, as
# the scheduler counts it, and a new database gets the row.
edit(
    "Widgets/Rundown/RundownWidgetHelper.h",
    "        if (unit == Output::DEFAULT_DELAY_IN_MILLISECONDS)\n            seconds = value / 1000.0;",
    "        if (unit != Output::DEFAULT_DELAY_IN_FRAMES)\n            seconds = value / 1000.0;",
    count=2,
    question="Q12",
)
edit(
    "Widgets/Rundown/RundownTimingBar.cpp",
    "RundownWidgetHelper::getDurationUnit() == Output::DEFAULT_DELAY_IN_MILLISECONDS, fps);",
    "RundownWidgetHelper::getDurationUnit() != Output::DEFAULT_DELAY_IN_FRAMES, fps);",
    count=1,
    question="Q12",
)
edit(
    "Widgets/Inspector/InspectorOutputWidget.cpp",
    """    QString currentUnit = DatabaseManager::getInstance().getConfigurationByName("DurationUnit").getValue();
    QString newUnit = (currentUnit == Output::DEFAULT_DELAY_IN_MILLISECONDS)""",
    """    QString currentUnit = DatabaseManager::getInstance().getConfigurationByName("DurationUnit").getValue();
    QString newUnit = (currentUnit != Output::DEFAULT_DELAY_IN_FRAMES)""",
    count=1,
    question="Q12",
)
edit(
    "Core/DatabaseManager.cpp",
    """#endif

        sql.prepare("UPDATE Configuration SET Value = :Value "
                    "WHERE Name = 'DatabaseVersion'");""",
    """#endif

        if (!sql.exec("INSERT INTO Configuration (Name, Value) VALUES('DurationUnit', 'Milliseconds')"))
        {
            QSqlDatabase::database().rollback();
            qFatal("Failed to execute sql query: %s, Error: %s", qPrintable(sql.lastQuery()), qPrintable(sql.lastError().text()));
        }

        sql.prepare("UPDATE Configuration SET Value = :Value "
                    "WHERE Name = 'DatabaseVersion'");""",
    count=1,
    question="Q12",
)

# Known issue 72 (item 412, nick 2026-12-10: fix both): the frozen check uses
# the last total time the server reported. updateOscWidget sets the file
# model's total to 0 after each update, so FrozenRules' "not at its end"
# rule never applied and a clip that ended on its last frame raised FROZEN.
# The end is the clip's out point (ClipWindow, file/time + file/clip), not
# the file's length, so a row with a Length that stops there does not alarm.
edit(
    "Widgets/Rundown/RundownMovieWidget.h",
    "        double lastTime = -1;\n",
    "        double lastTime = -1;\n"
    "        double lastTotal = 0; // the last total time reported, for checkFrozen (known issue 72)\n",
    count=1,
    question="KI 72",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    "    this->fileModel.setTotalTime(arguments.at(1).toDouble());\n\n    // A time that moved",
    "    this->fileModel.setTotalTime(arguments.at(1).toDouble());\n"
    "    this->lastTotal = arguments.at(1).toDouble();\n\n    // A time that moved",
    count=1,
    question="KI 72",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    "this->lastTime,\n                                           this->fileModel.getTotalTime(), this->playing",
    "this->lastTime,\n"
    "                                           ClipWindow::from(this->lastTime, this->lastTotal, this->fileModel.getClip(),\n"
    "                                                            this->fileModel.getTotalClip()).out,\n"
    "                                           this->playing",
    count=1,
    question="KI 72",
)
# Live run against a real CasparCG 2.4.3 (nick 2026-12-11: "fix them in both").
# MIXER MIPMAP is not a 2.4 command: the server answers 400 to the MIPMAP 0
# that Fill and Perspective sent every time. MIPMAP 1 goes only when the item
# asks for mipmapping.
edit(
    "Caspar/CasparDevice.cpp",
    '    writeMessage(QString("MIXER %1-%2 MIPMAP %3").arg(channel).arg(videolayer).arg((useMipmap == true) ? "1" : "0"));\n',
    "    if (useMipmap)\n"
    '        writeMessage(QString("MIXER %1-%2 MIPMAP 1").arg(channel).arg(videolayer));\n',
    count=4,
    question="real server: MIPMAP",
)

# The File Recorder's file/frame is a frame count: the time shown (and sent to
# Activity) is frames / fps, not the count read as seconds.
edit(
    "Widgets/Rundown/RundownFileRecorderWidget.cpp",
    """        this->widgetOscTime->setTime(this->fileModel.getTime());
        this->widgetOscTime->setFramesPerSecond(this->fileModel.getFramesPerSecond());
""",
    """        // file/frame counts frames: the time is frames / fps.
        const double seconds = this->fileModel.getTime() / this->fileModel.getFramesPerSecond();
        this->widgetOscTime->setTime(seconds);
        this->widgetOscTime->setFramesPerSecond(this->fileModel.getFramesPerSecond());
""",
    count=1,
    question="real server: recorder time",
)
edit(
    "Widgets/Rundown/RundownFileRecorderWidget.cpp",
    """                "RECORDER",
                this->fileModel.getTime(),
""",
    """                "RECORDER",
                seconds,
""",
    count=1,
    question="real server: recorder time",
)

# Clear Output takes a clip off air: its time stops because nothing plays, so
# the frozen watch forgets it and a raised FROZEN goes. A 2.4.3 server's last
# report (sent before the CLEAR) arrives about 20 ms after it, so the clip
# stays unwatched until it is played again (`cleared`).
edit(
    "Widgets/Rundown/RundownMovieWidget.h",
    "        bool frozen = false;\n",
    "        bool frozen = false;\n"
    "        bool cleared = false; // taken off air by a Clear Output, until played again\n",
    count=1,
    question="real server: FROZEN after Clear Output",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    "    this->loaded = false;\n    this->playing = true;\n    this->hasSentAutoPlay = false;\n",
    "    this->loaded = false;\n    this->playing = true;\n    this->cleared = false;\n    this->hasSentAutoPlay = false;\n",
    count=1,
    question="real server: FROZEN after Clear Output",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    "        this->loaded = false;\n        this->playing = true;\n        this->hasSentAutoPlay = false;\n",
    "        this->loaded = false;\n        this->playing = true;\n        this->cleared = false;\n        this->hasSentAutoPlay = false;\n",
    count=1,
    question="real server: FROZEN after Clear Output",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    "                                           this->playing, this->paused, frozenAfterMs());",
    "                                           this->playing && !this->cleared, this->paused, frozenAfterMs());",
    count=1,
    question="real server: FROZEN after Clear Output",
)
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    """            && (videolayer == -1 || videolayer == this->command.getVideolayer()))
            this->autoLoopController.stop();
    });
""",
    """            && (videolayer == -1 || videolayer == this->command.getVideolayer()))
        {
            this->autoLoopController.stop();
            // Off air: the time standing still now is not a freeze.
            this->frozenTimer.stop();
            this->lastTimeChange = 0;
            this->lastTime = -1;
            this->cleared = true;
            if (this->frozen)
                setFrozen(false);
        }
    });
""",
    count=1,
    question="real server: FROZEN after Clear Output",
)

# Transitions and embedded transforms on a real CasparCG 2.4.3 and 2.5.0
# (nick 2026-12-22: "yes fix all the transitions", in both clients).
#
# Known issue 115: five easing curves have another name on the server, which
# refuses the whole command (a PLAY plays nothing). They are translated where
# a command is written; lists, rundown files and settings keep their names.
add(
    "Common/TweenNames.h",
    """#pragma once

// The server's names for the easing curves. Header-only so tools/test-ndiinput.cpp
// can check it without the Core library.
//
// The client's lists hold five names the server does not know: it has the
// exponential curves as Expo (an embedded transform's entrance calls them
// Exponential), and it spells EaseOutInBack as EaseOutIntBack
// (common/tweener.cpp, server 2.3 to 2.5). It answers a name it does not know
// with 403: a MIXER value then does not change, and a PLAY or LOADBG puts
// nothing on the layer. The lists, the rundown files and the settings keep the
// client's names; a command translates on its way out.

#include <QtCore/QString>

namespace TweenNames
{
    inline QString serverName(const QString& tween)
    {
        if (tween == "EaseInExponential")
            return "EaseInExpo";
        if (tween == "EaseOutExponential")
            return "EaseOutExpo";
        if (tween == "EaseInOutExponential")
            return "EaseInOutExpo";
        if (tween == "EaseOutInExponential")
            return "EaseOutInExpo";
        if (tween == "EaseOutInBack")
            return "EaseOutIntBack";
        return tween;
    }
}
""",
    question="KI 115",
)
edit(
    "Caspar/CasparDevice.cpp",
    '#include "../Common/MediaListing.h"\n',
    '#include "../Common/MediaListing.h"\n#include "../Common/TweenNames.h"\n',
    count=1,
    question="KI 115",
)
edit(
    "Caspar/CasparDevice.cpp",
    ".arg(easing)",
    ".arg(TweenNames::serverName(easing))",
    count=23,
    question="KI 115",
)
edit(
    "Common/NdiInputRules.h",
    "#include <QtCore/QStringList>\n",
    "#include <QtCore/QStringList>\n\n#include \"TweenNames.h\"\n",
    count=1,
    question="KI 115",
)
edit(
    "Common/NdiInputRules.h",
    ".arg(transition).arg(duration).arg(tween).arg(direction)",
    ".arg(transition).arg(duration).arg(TweenNames::serverName(tween)).arg(direction)",
    count=1,
    question="KI 115",
)

# Known issue 113: the server puts the anchor point at the fill's position, so
# an anchor without a fill of its own needs the fill at the anchor.
edit(
    "Core/Commands/TransformData.h",
    "    void applyDeferred(CasparDevice* device, int channel, int videolayer);\n",
    """
    // The fill and anchor an item plays with. The server puts the anchor point
    // at the fill's position: with an anchor in the middle and the default fill
    // three quarters of the picture leave the screen at the top left. So an item
    // without a fill of its own gets one at its anchor and stays where it is.
    Fill placedFill() const;
    Anchor placedAnchor() const;

    // The value the entrance starts a property from, if it animates it.
    std::optional<float> entranceStart(const QString& property) const;

    void applyDeferred(CasparDevice* device, int channel, int videolayer);
    // The entrance's start value for an item with no other transform: only that
    // property, so mixer items on the layer keep what they set.
    void applyEntranceStart(CasparDevice* device, int channel, int videolayer);
""",
    count=1,
    question="KI 113, 114",
)
edit(
    "Core/Commands/TransformData.cpp",
    "void TransformData::applyDeferred(CasparDevice* device, int channel, int videolayer)\n",
    """std::optional<float> TransformData::entranceStart(const QString& property) const
{
    static const QStringList animated = { "opacity", "rotation", "brightness", "contrast", "saturation", "volume" };

    if (!entrance.has_value() || entrance->duration <= 0 || entrance->property != property || !animated.contains(property))
        return std::nullopt;

    return entrance->from;
}

TransformData::Anchor TransformData::placedAnchor() const
{
    if (anchor.has_value())
        return *anchor;

    // A rotation without an anchor turns about the middle.
    if (rotation.has_value() || entranceStart("rotation").has_value())
        return Anchor{0.5f, 0.5f};

    return Anchor{0, 0};
}

TransformData::Fill TransformData::placedFill() const
{
    if (fill.has_value())
        return *fill;

    const Anchor at = placedAnchor();
    return Fill{at.x, at.y, 1, 1, false};
}

void TransformData::applyDeferred(CasparDevice* device, int channel, int videolayer)
""",
    count=1,
    question="KI 113, 114",
)
edit(
    "Core/Commands/TransformData.cpp",
    """    if (fill.has_value())
        device->setFill(channel, videolayer, fill->x, fill->y, fill->scaleX, fill->scaleY, 0, "Linear", true, fill->mipmap);
    else
        device->setFill(channel, videolayer, 0, 0, 1, 1, 0, "Linear", true, false);
""",
    """    const Fill placed = placedFill();
    device->setFill(channel, videolayer, placed.x, placed.y, placed.scaleX, placed.scaleY, 0, "Linear", true, placed.mipmap);
""",
    count=1,
    question="KI 113",
)
edit(
    "Core/Commands/TransformData.cpp",
    """    // If rotation is set but anchor isn't, default to center (0.5, 0.5).
    if (anchor.has_value())
        device->setAnchor(channel, videolayer, anchor->x, anchor->y, true);
    else if (rotation.has_value())
        device->setAnchor(channel, videolayer, 0.5f, 0.5f, true);
    else
        device->setAnchor(channel, videolayer, 0, 0, true);

    if (rotation.has_value())
        device->setRotation(channel, videolayer, *rotation, true);
    else
        device->setRotation(channel, videolayer, 0, true);
""",
    """    const Anchor pivot = placedAnchor();
    device->setAnchor(channel, videolayer, pivot.x, pivot.y, true);

    // A property the entrance animates starts from the entrance's From value.
    auto value = [&](const char* property, const std::optional<float>& own, float byDefault) {
        return entranceStart(property).value_or(own.value_or(byDefault));
    };

    device->setRotation(channel, videolayer, value("rotation", rotation, 0), true);
""",
    count=1,
    question="KI 113, 114",
)
for prop in ["opacity", "brightness", "contrast", "saturation", "volume"]:
    setter = f"set{prop.capitalize()}"
    edit(
        "Core/Commands/TransformData.cpp",
        f"""    if ({prop}.has_value())
        device->{setter}(channel, videolayer, *{prop}, true);
    else
        device->{setter}(channel, videolayer, 1, true);
""",
        f"""    device->{setter}(channel, videolayer, value("{prop}", {prop}, 1), true);
""",
        count=1,
        question="KI 114",
    )

# Known issue 116: the blend modes' names on the server.
edit(
    "Core/Commands/TransformData.cpp",
    """            "Screen", "Overlay", "SoftLight", "HardLight", "ColorDodge",
            "ColorBurn", "LinearDodge", "LinearBurn", "LinearLight",
            "VividLight", "PinLight", "HardMix", "Reflect", "Glow",
""",
    """            "Screen", "Overlay", "Soft_Light", "Hard_Light", "Color_Dodge",
            "Color_Burn", "Linear_Dodge", "Linear_Burn", "Linear_Light",
            "Vivid_Light", "Pin_Light", "Hard_Mix", "Reflect", "Glow",
""",
    count=1,
    question="KI 116",
)

# Known issue 114: an entrance starts from its From value.
edit(
    "Core/Commands/TransformData.cpp",
    "void TransformData::applyEntrance(CasparDevice* device, int channel, int videolayer)\n",
    """void TransformData::applyEntranceStart(CasparDevice* device, int channel, int videolayer)
{
    if (device == nullptr || !entrance.has_value())
        return;

    const std::optional<float> from = entranceStart(entrance->property);
    if (!from.has_value())
        return;

    if (entrance->property == "opacity")
        device->setOpacity(channel, videolayer, *from, false);
    else if (entrance->property == "rotation")
        device->setRotation(channel, videolayer, *from, false);
    else if (entrance->property == "brightness")
        device->setBrightness(channel, videolayer, *from, false);
    else if (entrance->property == "contrast")
        device->setContrast(channel, videolayer, *from, false);
    else if (entrance->property == "saturation")
        device->setSaturation(channel, videolayer, *from, false);
    else if (entrance->property == "volume")
        device->setVolume(channel, videolayer, *from, false);
}

void TransformData::applyEntrance(CasparDevice* device, int channel, int videolayer)
""",
    count=1,
    question="KI 114",
)
for item in ["Audio", "Html", "ImageScroller", "Movie", "Still", "Template"]:
    for indent, server in [("        ", "device"), ("            ", "deviceShadow")]:
        commit = (
            f"{indent}    this->command.getTransform().commit({server}.data(), this->command.getChannel());\n"
            f"{indent}}}\n"
        )
        edit(
            f"Widgets/Rundown/Rundown{item}Widget.cpp",
            commit,
            commit
            + f"{indent}else\n{indent}{{\n"
            f"{indent}    this->command.getTransform().applyEntranceStart({server}.data(),\n"
            f"{indent}        this->command.getChannel(), this->command.getVideolayer());\n"
            f"{indent}}}\n",
            count=1,
            question="KI 114",
        )

# Known issue 117: Extract Transforms makes rows for clip, crop and anchor too,
# keeps a Fill's mipmap, holds a rotation in place as the item did, and leaves
# on the item what it has no row for.
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    """        return newWidget;
    };

    if (td->fill.has_value())
    {
""",
    """        return newWidget;
    };

    // An item with a rotation or an anchor plays with a fill at its anchor
    // (TransformData::placedFill); its rows need both to stay in place.
    if (td->rotation.has_value() || td->anchor.has_value())
    {
        const TransformData::Anchor anchor = td->placedAnchor();
        const TransformData::Fill fill = td->placedFill();
        td->anchor = anchor;
        td->fill = fill;
    }

    if (td->fill.has_value())
    {
""",
    count=1,
    question="KI 117",
)
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    "        fc->setScaleY(td->fill->scaleY);\n        fc->setDefer(true);\n",
    "        fc->setScaleY(td->fill->scaleY);\n        fc->setUseMipmap(td->fill->mipmap);\n        fc->setDefer(true);\n",
    count=1,
    question="KI 117",
)
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    """        vc->setVolume(*td->volume);
        vc->setDefer(true);
    }
""",
    """        vc->setVolume(*td->volume);
        vc->setDefer(true);
    }

    if (td->clip.has_value())
    {
        auto* w = insertItem(Rundown::CLIP);
        ClipCommand* cc = dynamic_cast<ClipCommand*>(w->getCommand());
        cc->setLeft(td->clip->x);
        cc->setTop(td->clip->y);
        cc->setWidth(td->clip->width);
        cc->setHeight(td->clip->height);
        cc->setDefer(true);
    }

    if (td->crop.has_value())
    {
        auto* w = insertItem(Rundown::CROP);
        CropCommand* cc = dynamic_cast<CropCommand*>(w->getCommand());
        cc->setLeft(td->crop->left);
        cc->setTop(td->crop->top);
        cc->setRight(td->crop->right);
        cc->setBottom(td->crop->bottom);
        cc->setDefer(true);
    }

    if (td->anchor.has_value())
    {
        auto* w = insertItem(Rundown::ANCHOR);
        AnchorCommand* ac = dynamic_cast<AnchorCommand*>(w->getCommand());
        ac->setPositionX(td->anchor->x);
        ac->setPositionY(td->anchor->y);
        ac->setDefer(true);
    }
""",
    count=1,
    question="KI 117",
)
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    """    // Clear the embedded transforms.
    td->clear();
""",
    """    // Clear what now has a row; the rest (perspective, levels, blend mode,
    // keyer, entrance) stays on the item.
    td->fill.reset();
    td->clip.reset();
    td->crop.reset();
    td->anchor.reset();
    td->opacity.reset();
    td->rotation.reset();
    td->brightness.reset();
    td->contrast.reset();
    td->saturation.reset();
    td->volume.reset();
""",
    count=1,
    question="KI 117",
)

# Known issue 118: embedded transforms stayed on the layer for the next item, and
# changed the outgoing picture before the new one was there (nick 2026-12-22: "we
# want to have the embedded transforms behave just like their name. contained
# within the object", and a separate mixer row applies to "only what is on air").
add(
    "Caspar/LayerTakes.h",
    """#pragma once

// Keeps an item's embedded transforms inside the item.
//
// The mixer's settings belong to a layer of the server, not to what plays on it.
// Left alone, they stay behind for whatever plays there next, and they change the
// outgoing picture as soon as they are sent, while the new clip still needs a frame
// or two to appear. This sits between the items and one server's connection and
// sees to three things:
//
//  - Every item starts on a clean layer: MIXER c-l CLEAR goes out ahead of its
//    content. That takes away what the item before it left and what mixer rows set:
//    a mixer row works on what is on air when it is played.
//  - When the settings change under a picture that is on air, the new content is
//    loaded behind it first and taken PRELOAD_MS later, together with its settings.
//  - An AutoPlay item waits behind a running clip (LOADBG ... AUTO). Its settings
//    wait with it until the clip runs out.
//
// What it cannot do: during a MIX, PUSH, SLIDE or WIPE the server draws the outgoing
// and the incoming picture as one layer, with one set of settings.
//
// Header-only, and without the connection, so that tools/test-layertakes.cpp can
// check it on its own.

#include <QtCore/QList>
#include <QtCore/QMap>
#include <QtCore/QPair>
#include <QtCore/QRegularExpression>
#include <QtCore/QString>
#include <QtCore/QStringList>

#include <algorithm>
#include <optional>

class LayerTakes
{
    public:
        // How long content is loaded behind the picture on air before it is taken. The
        // server needs one or two frames to open a clip or a page, and most of one for a
        // still or a colour, which is enough to tear them from their settings.
        static const qint64 PRELOAD_MS = 100;

        // How long before the end of a clip the item waiting behind it is taken, so that
        // the client is there before the server's own AUTO, which would show the new clip
        // with the old settings. About two frames.
        static const qint64 END_LEAD_MS = 60;

        // A clip whose time has not moved for this long is paused, or it has ended when
        // less than ENDED_MS of it is left.
        static const qint64 STILL_MS = 150;

        // A clip that ended holds its last frame, a frame or two short of its length.
        static const qint64 ENDED_MS = 100;

        // Reports of the same run differ by less than this.
        static const qint64 SAME_RUN_MS = 500;

        // An item is played on the layer. lines is all it sends, in order: its mixer
        // settings, its content and its entrance. Returns what to send now; poll() has
        // the rest.
        QStringList play(int channel, int videolayer, const QStringList& lines, qint64 now)
        {
            int at = 0;
            while (at < lines.count() && lines.at(at).startsWith("MIXER "))
                at++;
            if (at == lines.count())
                return lines;
            const QStringList own = lines.mid(0, at);
            const QString content = lines.at(at);
            const QStringList entrance = lines.mid(at + 1);

            Layer& layer = this->layers[qMakePair(channel, videolayer)];
            layer.held.reset();

            const bool block = std::any_of(own.begin(), own.end(),
                                           [](const QString& line) { return line.endsWith(" DEFER"); });

            // A block sets every property it knows. Only mixer rows can have set others
            // (the chroma key), and they are gone with CLEAR.
            QStringList before;
            if (!block || !layer.settings.has_value())
                before.append(QString("MIXER %1-%2 CLEAR").arg(channel).arg(videolayer));
            before.append(own);

            // An entrance leaves its property at its end value.
            const bool changes = !entrance.isEmpty() || !layer.settings.has_value() || layer.settings.value() != own;
            const QString play = QString("PLAY %1-%2").arg(channel).arg(videolayer);

            Held held;
            held.lines = before + QStringList(play) + entrance;
            held.settings = own + entrance;

            if (content.trimmed().endsWith(" AUTO"))
            {
                const bool waits = layer.clip.has_value() &&
                                   (!layer.clip->endsAt.has_value() || layer.clip->endsAt.value() > now);
                if (waits && layer.onAir)
                {
                    if (changes)
                    {
                        held.behindClip = true;
                        if (layer.clip->endsAt.has_value())
                            held.due = layer.clip->endsAt.value() - END_LEAD_MS;
                        layer.held = held;
                    }
                    return QStringList(content);
                }
            }
            else if (changes && layer.onAir && content.startsWith(play + " "))
            {
                held.due = now + PRELOAD_MS;
                layer.held = held;
                return QStringList("LOADBG" + content.mid(4));
            }

            layer.settings = own + entrance;
            layer.onAir = true;
            layer.clip.reset();
            return before + lines.mid(at);
        }

        // Any other command for the server: returns what to send now, which is the command
        // itself with what has to go ahead of it, or nothing when it waits for the item it
        // belongs to.
        QStringList pass(const QString& line)
        {
            const QStringList words = line.split(QRegularExpression("\\\\s+"), Qt::SkipEmptyParts);
            const QString verb = words.value(0).toUpper();
            const QStringList address = words.value(1).split('-');
            const QString what = words.value(2).toUpper();
            bool hasChannel = false;
            bool onLayer = false;
            const int channel = address.value(0).toInt(&hasChannel);
            const int videolayer = address.value(1).toInt(&onLayer);
            if (!hasChannel)
                return QStringList(line);

            QStringList out;
            for (auto it = this->layers.begin(); it != this->layers.end(); ++it)
            {
                if (it.key().first != channel || (onLayer && it.key().second != videolayer))
                    continue;

                Layer& layer = it.value();
                if (verb == "MIXER" && what != "COMMIT" && what != "MASTERVOLUME")
                {
                    // A mixer row played with the item, just after it.
                    if (layer.held.has_value() && !layer.held->behindClip && onLayer)
                    {
                        layer.held->lines.append(line);
                        layer.held->settings.reset();
                        return out;
                    }
                    layer.settings.reset();
                }
                else if (verb == "MIXER" && what == "COMMIT")
                {
                    // The rows that wait may be deferred.
                    if (layer.held.has_value() && !layer.held->settings.has_value())
                        layer.held->lines.append(line);
                }
                else if (verb == "CLEAR")
                {
                    layer.held.reset();
                    layer.onAir = false;
                    layer.clip.reset();
                }
                else if (onLayer && (verb == "STOP" || verb == "PLAY" || verb == "LOAD" || verb == "LOADBG"))
                {
                    // What waited comes first: a STOP brings on the item that is loaded with
                    // AUTO, and a load replaces it.
                    if (layer.held.has_value() && !(layer.held->behindClip && verb.startsWith("LOAD")))
                    {
                        layer.settings = layer.held->settings;
                        out.append(layer.held->lines);
                    }
                    layer.held.reset();
                    if (verb != "LOADBG")
                    {
                        layer.onAir = verb != "STOP";
                        layer.clip.reset();
                    }
                }
                else if (onLayer && verb == "PAUSE")
                {
                    if (layer.clip.has_value())
                        layer.clip->endsAt.reset();
                    if (layer.held.has_value() && layer.held->behindClip)
                        layer.held->due.reset();
                }
            }
            out.append(line);
            return out;
        }

        // The server says how much of the clip on a layer is left; looping when it starts
        // again at its end.
        void clip(int channel, int videolayer, qint64 remaining, bool looping, qint64 now)
        {
            const auto it = this->layers.find(qMakePair(channel, videolayer));
            if (it == this->layers.end())
                return;

            Layer& layer = it.value();
            const std::optional<Clip> last = layer.clip;
            const bool moved = !last.has_value() || last->remaining != remaining;

            Clip clip;
            clip.remaining = remaining;
            clip.movedAt = moved ? now : last->movedAt;
            const bool stands = now - clip.movedAt >= STILL_MS;
            if (!looping && !(stands && remaining > ENDED_MS))
            {
                if (moved)
                {
                    // Reports come late, never early: the earliest end is the truest.
                    const qint64 at = now + remaining;
                    const bool same = last.has_value() && last->endsAt.has_value() && qAbs(last->endsAt.value() - at) < SAME_RUN_MS;
                    clip.endsAt = same ? qMin(last->endsAt.value(), at) : at;
                }
                else
                    clip.endsAt = last->endsAt.value_or(now);
            }
            layer.clip = clip;

            if (layer.held.has_value() && layer.held->behindClip)
            {
                layer.held->due.reset();
                if (clip.endsAt.has_value())
                    layer.held->due = clip.endsAt.value() - END_LEAD_MS;
            }
        }

        // When poll() has something to send.
        std::optional<qint64> nextDeadline() const
        {
            std::optional<qint64> next;
            for (const Layer& layer : this->layers)
            {
                if (layer.held.has_value() && layer.held->due.has_value() && (!next.has_value() || layer.held->due.value() < next.value()))
                    next = layer.held->due;
            }
            return next;
        }

        // What is due by now, layer by layer.
        QStringList poll(qint64 now)
        {
            QStringList out;
            for (Layer& layer : this->layers)
            {
                if (!layer.held.has_value() || !layer.held->due.has_value() || layer.held->due.value() > now)
                    continue;
                out.append(layer.held->lines);
                layer.settings = layer.held->settings;
                layer.onAir = true;
                layer.clip.reset();
                layer.held.reset();
            }
            return out;
        }

    private:
        // When the clip on a layer runs out, as far as the server's reports tell.
        struct Clip
        {
            // Not set while it loops or is paused.
            std::optional<qint64> endsAt;
            qint64 remaining = 0;
            qint64 movedAt = 0;
        };

        // Commands that wait for their moment.
        struct Held
        {
            QStringList lines;
            // The mixer settings the layer has once they are sent, not set when a mixer
            // row's are among them.
            std::optional<QStringList> settings;
            // Not set until it is known when the clip in front ends.
            std::optional<qint64> due;
            // Waits for the end of the clip in front.
            bool behindClip = false;
        };

        struct Layer
        {
            // The mixer settings the last item set, not set when something else has changed
            // them since (or nothing is known).
            std::optional<QStringList> settings;
            // Whether an item is on air.
            bool onAir = false;
            std::optional<Clip> clip;
            std::optional<Held> held;
        };

        QMap<QPair<int, int>, Layer> layers;
};
""",
    question="118",
)
edit(
    "Caspar/CMakeLists.txt",
    "    CasparDevice.cpp CasparDevice.h\n",
    "    CasparDevice.cpp CasparDevice.h\n    LayerTakes.h\n",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.h",
    """#include "Shared.h"

#include <QtCore/QObject>
""",
    """#include "Shared.h"

#include "LayerTakes.h"

#include <QtCore/QObject>
#include <QtCore/QStringList>
""",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.h",
    """        Q_SLOT void connectDevice();

        // A command was written""",
    """        Q_SLOT void connectDevice();

        // The server's clip on a layer has remaining seconds to go: what an AutoPlay
        // item that waits behind it needs to know (see LayerTakes.h).
        void clipRemaining(int channel, int videolayer, double remaining, bool looping);

        // A command was written""",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.h",
    """        void writeMessage(const QString& message);

    private:
""",
    """        void writeMessage(const QString& message);

    private:
        // Collects what an item sends while it is played, for LayerTakes.
        friend class LayerTake;
        void beginTake();
        void endTake(int channel, int videolayer);

        LayerTakes takes;
        QTimer* takesTimer = nullptr;
        bool taking = false;
        QStringList taken;

        void send(const QStringList& messages);
        void scheduleTakes();

""",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.h",
    """        Q_SLOT void setDisconnected();
};
""",
    """        Q_SLOT void setDisconnected();
};

// An item is played on a layer of a device, for as long as this lives: put it ahead of
// the item's mixer settings, its content and its entrance.
class CASPAR_EXPORT LayerTake
{
    public:
        explicit LayerTake(AmcpDevice& device, int channel, int videolayer)
            : device(device), channel(channel), videolayer(videolayer)
        {
            this->device.beginTake();
        }

        ~LayerTake()
        {
            this->device.endTake(this->channel, this->videolayer);
        }

        LayerTake(const LayerTake&) = delete;
        LayerTake& operator=(const LayerTake&) = delete;

    private:
        AmcpDevice& device;
        int channel = 0;
        int videolayer = 0;
};
""",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.cpp",
    """#include <QtCore/QStringList>
#include <QtCore/QThread>
""",
    """#include <QtCore/QDeadlineTimer>
#include <QtCore/QStringList>
#include <QtCore/QThread>
""",
    count=1,
    question="118",
)
edit(
    "Caspar/AmcpDevice.cpp",
    """void AmcpDevice::writeMessage(const QString& message)
{
    if (this->connected && !this->disableCommands)
    {
        this->socket->write""",
    """// Milliseconds on the clock the timers run on.
static qint64 nowMs()
{
    return QDeadlineTimer::current(Qt::PreciseTimer).deadline();
}

void AmcpDevice::writeMessage(const QString& message)
{
    if (this->taking)
        this->taken.append(message);
    else
    {
        send(this->takes.pass(message));
        scheduleTakes();
    }
}

void AmcpDevice::beginTake()
{
    this->taking = true;
    this->taken.clear();
}

void AmcpDevice::endTake(int channel, int videolayer)
{
    this->taking = false;
    send(this->takes.play(channel, videolayer, this->taken, nowMs()));
    scheduleTakes();
}

void AmcpDevice::clipRemaining(int channel, int videolayer, double remaining, bool looping)
{
    this->takes.clip(channel, videolayer, static_cast<qint64>(qMax(remaining, 0.0) * 1000.0), looping, nowMs());
    scheduleTakes();
}

void AmcpDevice::scheduleTakes()
{
    if (this->takesTimer == nullptr)
    {
        this->takesTimer = new QTimer(this);
        this->takesTimer->setSingleShot(true);
        this->takesTimer->setTimerType(Qt::PreciseTimer);
        QObject::connect(this->takesTimer, &QTimer::timeout, this, [this]() {
            send(this->takes.poll(nowMs()));
            scheduleTakes();
        });
    }

    const std::optional<qint64> next = this->takes.nextDeadline();
    if (next.has_value())
        this->takesTimer->start(static_cast<int>(qMax<qint64>(next.value() - nowMs(), 0)));
    else
        this->takesTimer->stop();
}

void AmcpDevice::send(const QStringList& messages)
{
    if (!this->connected || this->disableCommands)
        return;

    foreach (const QString& message, messages)
    {
        this->socket->write""",
    count=1,
    question="118",
)
for widget in [
    "Movie",
    "Still",
    "Template",
    "Html",
    "Audio",
    "ImageScroller",
    "FadeToBlack",
    "SolidColor",
    "NdiInput",
    "RouteChannel",
    "RouteVideolayer",
    "DeckLinkInput",
]:
    path = f"Widgets/Rundown/Rundown{widget}Widget.cpp"
    take(path, f"Rundown{widget}Widget::executePlay()")

# Next cut to the item that waited with AUTO, whose transforms had been sent with
# the LOADBG. They wait with it now, so Next sends them.
for device in ["device", "deviceShadow"]:
    pad = "            " if device == "device" else "                "
    indent = " " * len(f"{device}->playMovie(")
    play = (
        f"{pad}{device}->playMovie(this->command.getChannel(), this->command.getVideolayer(), this->command.getVideoName(),\n"
        f"{pad}{indent}this->command.getTransition(), this->command.getTransitionDuration(), this->command.getTween(),\n"
        f"{pad}{indent}this->command.getDirection(), this->command.getSeek(), this->command.getLength(),\n"
        f"{pad}{indent}this->command.getLoop(), false);\n"
    )
    edit(
        "Widgets/Rundown/RundownMovieWidget.cpp",
        play + ("\n" if device == "device" else ""),
        f"""{pad}LayerTake take(*{device}, this->command.getChannel(), this->command.getVideolayer());
{pad}if (this->command.getTransform().hasAnyTransform())
{pad}{{
{pad}    this->command.getTransform().applyDeferred({device}.data(),
{pad}        this->command.getChannel(), this->command.getVideolayer());
{pad}    this->command.getTransform().commit({device}.data(), this->command.getChannel());
{pad}}}
{pad}else
{pad}{{
{pad}    this->command.getTransform().applyEntranceStart({device}.data(),
{pad}        this->command.getChannel(), this->command.getVideolayer());
{pad}}}

{play}
{pad}if (this->command.getTransform().entrance.has_value())
{pad}    this->command.getTransform().applyEntrance({device}.data(),
{pad}        this->command.getChannel(), this->command.getVideolayer());
""",
        count=1,
        question="118",
    )
edit(
    "Widgets/Rundown/RundownMovieWidget.cpp",
    """        bool earlyEventFired = false;
""",
    """        // The item waiting behind this clip is taken as it ends.
        if (this->playing && this->fileModel.getTotalClip() > 0)
        {
            const QSharedPointer<CasparDevice> device = DeviceManager::getInstance().getDeviceByName(this->model.getDeviceName());
            if (device != NULL)
                device->clipRemaining(this->command.getChannel(), this->command.getVideolayer(), window.remaining, this->command.getLoop());

            foreach (const DeviceModel& model, DeviceManager::getInstance().getDeviceModels())
            {
                if (model.getShadow() == "No")
                    continue;

                const QSharedPointer<CasparDevice> deviceShadow = DeviceManager::getInstance().getDeviceByName(model.getName());
                if (deviceShadow != NULL)
                    deviceShadow->clipRemaining(this->command.getChannel(), this->command.getVideolayer(), window.remaining, this->command.getLoop());
            }
        }

        bool earlyEventFired = false;
""",
    count=1,
    question="118",
)
# A mixer row works on what is on air when it is played, so Extract Transforms puts
# its rows below the item, with the Commit last. They went above it.
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    "    int insertRow = parentItem->indexOfChild(currentItem);\n    int channel = rundownWidget",
    "    // Below the item: a mixer row works on what is on air when it is played.\n"
    "    int insertRow = parentItem->indexOfChild(currentItem) + 1;\n    int channel = rundownWidget",
    count=1,
    question="118",
)
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    """        parentItem->insertChild(insertRow, newItem);
        QWidget* qw = dynamic_cast<QWidget*>(newWidget);
""",
    """        parentItem->insertChild(insertRow++, newItem);
        QWidget* qw = dynamic_cast<QWidget*>(newWidget);
""",
    count=1,
    question="118",
)
edit(
    "Widgets/Rundown/RundownTreeWidget.cpp",
    """        insertRow = parentItem->indexOfChild(currentItem); // re-read since items were inserted before
        auto* commitWidget""",
    """        // Last, as it brings on the deferred rows above it.
        auto* commitWidget""",
    count=1,
    question="118",
)

print("decided fixes applied to", client)
