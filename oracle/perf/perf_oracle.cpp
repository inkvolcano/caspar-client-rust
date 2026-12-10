// The C++ client's own code, timed on the workloads the Rust benches time, so
// docs/performance.md compares the two on one machine rather than against
// numbers taken on another one.
//
//   perf_oracle <fixtures dir>        prints "<bench id> <median ms> <min ms>"
//
// The fixtures are written by `cargo run -p caspar-perf --bin perf-fixtures`,
// so both sides read the same bytes. Bench ids match the Rust Criterion ids.
//
// What is compiled from the original, unmodified: AmcpDevice, CasparDevice,
// Models, Timecode, MediaListing.h, UndoSnapshot.h, RundownTiming.h, and
// QImage::scaled as NdiReceiver calls it. What is copied here because it is welded
// to a socket or a widget: AmcpDevice::readMessage's six-line framing loop and
// LibraryWidget::applySort's body (minus the database read of the sort key).
// Both are copied verbatim apart from that.

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>
#include <QtCore/QVector>
#include <QtCore5Compat/QTextCodec>

#include <algorithm>
#include <chrono>
#include <functional>
#include <vector>

#define private public
#define protected public
#include "CasparDevice.h"
#undef private
#undef protected

#include "MediaListing.h"
#include "RundownTiming.h"
#include "Timecode.h"
#include "UndoSnapshot.h"

#include <QtGui/QImage>

#include "bench.h"

// AmcpDevice with nothing listening: the parser alone. The replies are
// counted and dropped, as the Rust bench collects and drops them.
class ParseOnly : public AmcpDevice
{
public:
    ParseOnly() : AmcpDevice("127.0.0.1", 5250) {}
    int replies = 0;
    void sendNotification() override { replies++; resetDevice(); }
};

// AmcpDevice::readMessage, with the socket's readAll replaced by `read`-byte
// slices of the fixture.
template <typename Device>
static void feed(Device& device, const QByteArray& bytes, int read)
{
    QTextDecoder* decoder = new QTextDecoder(QTextCodec::codecForName("UTF-8"));
    QString fragments;
    for (int offset = 0; offset < bytes.size(); offset += read)
    {
        fragments += decoder->toUnicode(bytes.mid(offset, read));

        int position;
        while ((position = fragments.indexOf("\r\n")) != -1)
        {
            QString line = fragments.left(position);
            fragments.remove(0, position + 2);

            device.parseLine(line);
        }
    }
    delete decoder;
}

static QByteArray readFile(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) { out << "cannot read " << path << Qt::endl; ::exit(2); }
    return file.readAll();
}

// LibraryWidget::applySort's body. The rows carry what LibraryModel does:
// name, size, timestamp and the timecode string.
struct Row { QString name; qint64 size; QString timestamp; QString timecode; };

static QVector<int> applySort(const QList<Row>& models, MediaListing::SortBy sortBy)
{
    QVector<QPair<MediaListing::Entry, int>> keyed;
    keyed.reserve(models.count());
    for (int i = 0; i < models.count(); i++)
    {
        const Row& model = models.at(i);

        MediaListing::Entry entry;
        entry.name = model.name;
        entry.sizeBytes = model.size;
        entry.timestamp = model.timestamp;
        entry.durationMs = MediaListing::msFromTimecode(model.timecode);

        keyed.append(qMakePair(entry, i));
    }

    std::stable_sort(keyed.begin(), keyed.end(),
                     [sortBy](const QPair<MediaListing::Entry, int>& left, const QPair<MediaListing::Entry, int>& right) {
        return MediaListing::lessThan(left.first, right.first, sortBy);
    });

    QVector<int> sorted;
    sorted.reserve(models.count());
    for (const auto& key : keyed)
        sorted.append(key.second);
    return sorted;
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc < 2) { out << "usage: perf_oracle <fixtures dir>" << Qt::endl; return 2; }
    const QString dir = QString::fromLocal8Bit(argv[1]);
    const QByteArray amcp = readFile(dir + "/cls_amcp.bin");
    const QByteArray library = readFile(dir + "/cls_library.bin");
    const QStringList timecodes = QString::fromUtf8(readFile(dir + "/timecodes.txt")).split('\n', Qt::SkipEmptyParts);
    const int socketRead = 64 * 1024;

    // ---------------------------------------------------------------- amcp --
    bench("amcp/cls_40k_lines_parse_64k_reads", 20, [&] {
        ParseOnly device; feed(device, amcp, socketRead); sink += device.replies;
    });
    bench("amcp/cls_40k_lines_parse_one_read", 20, [&] {
        ParseOnly device; feed(device, amcp, amcp.size()); sink += device.replies;
    });
    bench("amcp/cls_10k_clips_to_media_list", 20, [&] {
        CasparDevice device("127.0.0.1");
        QObject::connect(&device, &CasparDevice::mediaChanged,
                         [&](const QList<CasparMedia>& items, CasparDevice&) { sink += items.count(); });
        feed(device, library, socketRead);
    });

    // ------------------------------------------------------------- library --
    QStringList lines = QString::fromUtf8(library).split("\r\n");
    lines.removeFirst();                       // 200 CLS OK
    while (!lines.isEmpty() && lines.last().isEmpty()) lines.removeLast();

    bench("library/parse_10k_cls_lines", 20, [&] {
        QList<MediaListing::Entry> entries;
        for (const QString& line : lines) entries.append(MediaListing::parseLine(line));
        sink += entries.count();
    });

    QList<MediaListing::Entry> entries;
    for (const QString& line : lines) entries.append(MediaListing::parseLine(line));

    bench("library/timecode_10k_from_seconds", 20, [&] {
        QStringList shown;
        for (const auto& e : entries)
            if (e.hasDuration() && e.fps > 0.0) shown.append(Timecode::fromTime(e.durationMs / 1000.0, e.fps, false));
        sink += shown.count();
    });

    QList<Row> rows;
    for (int i = 0; i < entries.count(); i++)
        rows.append(Row{ entries[i].name, entries[i].sizeBytes, entries[i].timestamp, timecodes.value(i) });

    for (auto sort : { MediaListing::SortBy::Name, MediaListing::SortBy::Newest,
                       MediaListing::SortBy::Largest, MediaListing::SortBy::Longest })
    {
        bench("library/sort_10k_by_" + MediaListing::toKey(sort), 20, [&] { sink += applySort(rows, sort).count(); });
    }

    // ------------------------------------------------------------ qtcompat --
    QList<double> values;
    for (int i = 0; i < 1000; i++) values.append(i * 0.137 - 50.0);
    bench("qtcompat/fmt_g_1000", 50, [&] {
        QStringList s; for (double v : values) s.append(QString("%1").arg(v)); sink += s.count();
    });
    QByteArray data(1048576, 0);
    for (int i = 0; i < data.size(); i++) data[i] = char(i * 31);
    bench("qtcompat/checksum_1mib", 50, [&] { sink += qChecksum(QByteArrayView(data)); });
    QStringList names;
    for (const QString& line : lines) names.append(line);
    bench("qtcompat/compare_case_insensitive_10k", 50, [&] {
        int n = 0;
        for (int i = 0; i + 1 < names.count(); i++) if (QString::compare(names[i], names[i + 1], Qt::CaseInsensitive) < 0) n++;
        sink += n;
    });
    // ------------------------------------------------------------- rundown --
    const QString rundown = QString::fromUtf8(readFile(dir + "/rundown.xml"));
    bench("rundown/undo_pack_2000_items", 20, [&] { sink += UndoSnapshot::pack(rundown).size(); });
    const QByteArray packed = UndoSnapshot::pack(rundown);
    if (UndoSnapshot::unpack(packed) != rundown) { out << "undo round trip failed" << Qt::endl; return 1; }
    bench("rundown/undo_unpack_2000_items", 20, [&] { sink += UndoSnapshot::unpack(packed).size(); });
    bench("rundown/hard_out_in_2000_items", 20, [&] { sink += RundownTiming::hardOutIn(rundown).size(); });

    // ----------------------------------------------------------------- ndi --
    // NdiReceiver: the frame wrapped as ARGB32, scaled to the tile.
    QByteArray frame = readFile(dir + "/frame_1080p.bgra");
    const QImage img(reinterpret_cast<const uchar*>(frame.constData()), 1920, 1080, 1920 * 4, QImage::Format_ARGB32);
    bench("ndi/scale_1080p_to_480x270_smooth", 20, [&] {
        sink += img.scaled(480, 270, Qt::KeepAspectRatio, Qt::SmoothTransformation).width();
    });
    bench("ndi/scale_1080p_to_480x270_fast", 20, [&] {
        sink += img.scaled(480, 270, Qt::KeepAspectRatio, Qt::FastTransformation).width();
    });
    return 0;
}
