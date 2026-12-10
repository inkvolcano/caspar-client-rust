// How Qt names the modifiers on the OS it runs on: the rule the Rust client
// follows when it turns an egui key press into a hotkey's text.
//
// Settings stores a hotkey as QKeySequence::toString(PortableText), which is
// the same on every OS ("Ctrl+Shift+N"). What differs is which physical key
// each name stands for. On macOS Qt swaps Command and Control (unless
// AA_MacDontSwapCtrlAndMeta is set, which the client does not do): Command is
// Qt::ControlModifier / Key_Control and Control is Qt::MetaModifier / Key_Meta.
// NativeText shows the physical key ("⌘S" on macOS, "Ctrl+S" elsewhere), so a
// row here pairs the key a person holds with the text Settings stores.
//
// Output, one row per line, tab separated:
//
//   <case>  <NativeText>  <PortableText>
//
// mod:*  a modifier held with A; key:*  the modifier key pressed on its own;
// std:*  a QKeySequence::StandardKey as the platform theme binds it (its first
// binding), which shows that the "Ctrl" of the standard shortcuts is Command
// on macOS.
//
// Runs on the platform's own QPA plugin on macOS (the standard key bindings
// come from the platform theme) and offscreen elsewhere.

#include <QtCore/QTextStream>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeySequence>

static void row(QTextStream& out, const char* name, const QKeySequence& seq)
{
    out << name << "\t" << seq.toString(QKeySequence::NativeText) << "\t"
        << seq.toString(QKeySequence::PortableText) << "\n";
}

int main(int argc, char* argv[])
{
#ifndef Q_OS_MACOS
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");
#endif
    QGuiApplication app(argc, argv);
    QTextStream out(stdout);

    row(out, "mod:CTRL", QKeySequence(Qt::CTRL | Qt::Key_A));
    row(out, "mod:META", QKeySequence(Qt::META | Qt::Key_A));
    row(out, "mod:ALT", QKeySequence(Qt::ALT | Qt::Key_A));
    row(out, "mod:SHIFT", QKeySequence(Qt::SHIFT | Qt::Key_A));
    row(out, "mod:CTRL+SHIFT", QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_N));
    row(out, "mod:META+CTRL", QKeySequence(Qt::META | Qt::CTRL | Qt::Key_S));
    row(out, "mod:ALL", QKeySequence(Qt::META | Qt::CTRL | Qt::ALT | Qt::SHIFT | Qt::Key_A));

    row(out, "key:Control", QKeySequence(Qt::Key_Control));
    row(out, "key:Meta", QKeySequence(Qt::Key_Meta));
    row(out, "key:Alt", QKeySequence(Qt::Key_Alt));
    row(out, "key:Shift", QKeySequence(Qt::Key_Shift));

    const struct { const char* name; QKeySequence::StandardKey key; } standard[] = {
        {"std:Save", QKeySequence::Save},
        {"std:Copy", QKeySequence::Copy},
        {"std:Undo", QKeySequence::Undo},
        {"std:New", QKeySequence::New},
    };
    for (const auto& s : standard)
    {
        const QList<QKeySequence> bindings = QKeySequence::keyBindings(s.key);
        row(out, s.name, bindings.isEmpty() ? QKeySequence() : bindings.first());
    }
    return 0;
}
