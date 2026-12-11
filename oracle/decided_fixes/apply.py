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
print("decided fixes applied to", client)
