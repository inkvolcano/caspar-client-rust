// QUndoStack as the rundown uses it (TreeSnapshotCommand in
// RundownTreeBaseWidget.cpp), driven by a script on stdin, one op a line:
//
//   push <label>   a TreeSnapshotCommand from the current state to a new one
//   undo | redo    QUndoStack::undo / redo
//   limit <n>      QUndoStack::setUndoLimit (Qt warns and ignores it while
//                  the stack holds steps)
//   clear          QUndoStack::clear
//
// After each op it prints the op, the state a restore went to (or -), and
// count index undoLimit canUndo canRedo undoText|redoText.
// The Rust side is crates/caspar-rundown/tests/undo_stack_vs_qt.rs.
#include <QtCore/QCoreApplication>
#include <QtCore/QTextStream>
#include <QtGui/QUndoStack>

static int g_state = 0;    // what the "tree" holds now
static int g_next = 1;     // the next new state
static int g_restored = -1;

class SnapshotCommand : public QUndoCommand
{
public:
    SnapshotCommand(const QString& text, int before, int after)
        : QUndoCommand(text), m_before(before), m_after(after) {}
    void undo() override { g_state = m_before; g_restored = m_before; }
    void redo() override
    {
        if (m_first) { m_first = false; return; }
        g_state = m_after;
        g_restored = m_after;
    }
private:
    int m_before, m_after;
    bool m_first = true;
};

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    qputenv("QT_LOGGING_RULES", "*.warning=false");
    QUndoStack stack;
    stack.setUndoLimit(50);
    QTextStream in(stdin), out(stdout);
    QString line;
    while (in.readLineInto(&line))
    {
        g_restored = -1;
        if (line.startsWith("push "))
        {
            int before = g_state;
            g_state = g_next++;
            stack.push(new SnapshotCommand(line.mid(5), before, g_state));
        }
        else if (line == "undo") stack.undo();
        else if (line == "redo") stack.redo();
        else if (line.startsWith("limit ")) stack.setUndoLimit(line.mid(6).toInt());
        else if (line == "clear") stack.clear();
        else if (line.isEmpty()) continue;
        out << line << " => " << (g_restored < 0 ? QString("-") : QString::number(g_restored))
            << " state=" << g_state << " count=" << stack.count() << " index=" << stack.index()
            << " limit=" << qMax(0, stack.undoLimit()) << " can=" << int(stack.canUndo()) << int(stack.canRedo())
            << " text=" << stack.undoText() << "|" << stack.redoText() << "\n";
    }
    return 0;
}
