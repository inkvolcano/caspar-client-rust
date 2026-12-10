// The timing helper both perf oracles share: warm up for half a second, then
// time each call; median and minimum in milliseconds, one line per bench.
#pragma once

#include <QtCore/QString>
#include <QtCore/QTextStream>

#include <algorithm>
#include <chrono>
#include <functional>
#include <vector>

static QTextStream out(stdout);
static volatile qint64 sink = 0;

// `setup` runs before each call of `body` and is not timed.
static void bench(const QString& id, int runs, const std::function<void()>& body,
                  const std::function<void()>& setup = [] {})
{
    using clock = std::chrono::steady_clock;
    const auto warmStart = clock::now();
    while (clock::now() - warmStart < std::chrono::milliseconds(500)) { setup(); body(); }

    std::vector<double> ms;
    for (int i = 0; i < runs; i++)
    {
        setup();
        const auto start = clock::now();
        body();
        ms.push_back(std::chrono::duration<double, std::milli>(clock::now() - start).count());
    }
    std::sort(ms.begin(), ms.end());
    out << id << " " << QString::number(ms[ms.size() / 2], 'f', 4) << " " << QString::number(ms.front(), 'f', 4) << Qt::endl;
}
