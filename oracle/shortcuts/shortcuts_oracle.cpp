// The keyboard rules the Rust client's shortcuts module must match, asked of
// the original's own code and of Qt itself:
//
//   keyseq    QKeySequence::fromString / toString(PortableText), as the hotkey
//             settings are read from and written to the Configuration table;
//   override  which key presses a QLineEdit / QTextEdit claims through
//             ShortcutOverride, so the window's shortcuts do not see them
//             (the release hotkeys probe the focused widget the same way);
//   names     every key code with a portable name (the table the Rust
//             parser and writer carry);
//   release   the original's Common/HotkeyRelease.h driven by a scripted trace.
//
// Input is one case per line on stdin; output is one line per case.

#include "HotkeyRelease.h"

#include <QtCore/QTextStream>
#include <QtGui/QKeyEvent>
#include <QtGui/QKeySequence>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QTextEdit>
#include <QtWidgets/QPlainTextEdit>

#include <cstdio>
#include <string>

static QString hex(int v)
{
    return QString("0x%1").arg(uint(v), 8, 16, QChar('0'));
}

static int keyseq(QTextStream& in, QTextStream& out)
{
    while (!in.atEnd())
    {
        const QString line = in.readLine();
        const QKeySequence seq = QKeySequence::fromString(line);
        out << line << "\t" << seq.count();
        for (int i = 0; i < seq.count(); i++)
            out << "\t" << hex(seq[i].toCombined());
        out << "\t=> " << seq.toString(QKeySequence::PortableText) << "\n";
    }
    return 0;
}

static bool claims(QWidget* widget, const QKeyCombination& combination)
{
    QKeyEvent probe(QEvent::ShortcutOverride, combination.key(), combination.keyboardModifiers(),
                    (combination.key() < Qt::Key_Escape && combination.key() >= Qt::Key_Space)
                        ? QString(QChar(int(combination.key()))) : QString());
    probe.ignore();
    QCoreApplication::sendEvent(widget, &probe);
    return probe.isAccepted();
}

static int shortcutOverride(QTextStream& in, QTextStream& out)
{
    QLineEdit lineEdit;
    QLineEdit readOnly;
    readOnly.setReadOnly(true);
    QTextEdit textEdit;
    lineEdit.setText("some text");
    readOnly.setText("some text");
    textEdit.setPlainText("some text");
    while (!in.atEnd())
    {
        const QString line = in.readLine();
        const QKeySequence seq = QKeySequence::fromString(line);
        if (seq.count() != 1)
        {
            out << line << "\tnot one key\n";
            continue;
        }
        out << line << "\tlineedit=" << (claims(&lineEdit, seq[0]) ? 1 : 0)
            << "\treadonly=" << (claims(&readOnly, seq[0]) ? 1 : 0)
            << "\ttextedit=" << (claims(&textEdit, seq[0]) ? 1 : 0) << "\n";
    }
    return 0;
}

// Every key code Qt has a portable name for, as toString writes it.
static int names(QTextStream& out)
{
    const int ranges[][2] = {{0x01000000, 0x01001200}, {0x01010000, 0x01020100}, {0x01100000, 0x01100100}};
    for (const auto& range : ranges)
    {
        for (int key = range[0]; key < range[1]; key++)
        {
            const QString name = QKeySequence(key).toString(QKeySequence::PortableText);
            // Codes without a name come out as the character of that code.
            bool named = name.size() >= 2;
            for (const QChar c : name)
                named = named && c.unicode() >= 0x20 && c.unicode() < 0x7f;
            if (named)
                out << hex(key) << "\t" << name << "\n";
        }
    }
    return 0;
}

// A key as the cases write it: a portable string, or a combined code in hex
// (bare modifier keys have no portable string of their own).
static QKeyCombination parseKey(const QString& text)
{
    if (text.startsWith("0x"))
        return QKeyCombination::fromCombined(text.mid(2).toInt(nullptr, 16));
    return QKeySequence::fromString(text)[0];
}

static const char* outcomeName(HotkeyRelease::Outcome outcome)
{
    switch (outcome)
    {
        case HotkeyRelease::Outcome::Ignored: return "Ignored";
        case HotkeyRelease::Outcome::Armed: return "Armed";
        case HotkeyRelease::Outcome::Swallowed: return "Swallowed";
        case HotkeyRelease::Outcome::Cancelled: return "Cancelled";
        case HotkeyRelease::Outcome::Fired: return "Fired";
    }
    return "?";
}

// Lines:  bind <portable key> <id>   |   press <portable key> <repeat 0/1>
//         release <portable key> <repeat 0/1>   |   reset   |   new
static int release(QTextStream& in, QTextStream& out)
{
    QList<HotkeyRelease::Binding> bindings;
    HotkeyRelease::Arming arming;
    while (!in.atEnd())
    {
        const QString line = in.readLine();
        const QStringList parts = line.split(' ', Qt::SkipEmptyParts);
        if (parts.isEmpty())
            continue;
        out << line << "\t";
        if (parts[0] == "new")
        {
            bindings.clear();
            arming = HotkeyRelease::Arming();
            out << "ok\n";
        }
        else if (parts[0] == "reset")
        {
            arming.reset();
            out << "armed=" << arming.armedAction() << "\n";
        }
        else if (parts[0] == "bind")
        {
            const QKeyCombination c = parseKey(parts[1]);
            bindings.append(HotkeyRelease::Binding{int(c.key()), c.keyboardModifiers(), parts[2].toInt()});
            out << "ok\n";
        }
        else
        {
            const QKeyCombination c = parseKey(parts[1]);
            const bool repeat = parts[2] == "1";
            if (parts[0] == "press")
            {
                const int binding = HotkeyRelease::match(bindings, int(c.key()), c.keyboardModifiers());
                const HotkeyRelease::Outcome o = arming.press(int(c.key()), repeat, binding);
                out << "match=" << binding << " " << outcomeName(o) << " armed=" << arming.armedAction() << "\n";
            }
            else
            {
                int fired = -2;
                const HotkeyRelease::Outcome o = arming.release(int(c.key()), repeat, &fired);
                out << outcomeName(o) << " fired=" << fired << " armed=" << arming.armedAction() << "\n";
            }
        }
    }
    return 0;
}

int main(int argc, char* argv[])
{
    // Offscreen by default: Qt's base platform theme, whose keyboard scheme
    // is Windows'. Run under X with QT_QPA_PLATFORM=xcb for the X11 scheme
    // a Linux desktop gets (build.sh writes both).
    if (!qEnvironmentVariableIsSet("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    QTextStream in(stdin);
    QTextStream out(stdout);
    const QString mode = argc > 1 ? QString(argv[1]) : QString();
    if (mode == "keyseq")
        return keyseq(in, out);
    if (mode == "override")
        return shortcutOverride(in, out);
    if (mode == "names")
        return names(out);
    if (mode == "release")
        return release(in, out);
    fprintf(stderr, "usage: shortcuts_oracle keyseq|override|release < cases\n");
    return 2;
}
