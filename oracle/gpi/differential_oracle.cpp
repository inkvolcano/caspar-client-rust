// Differential oracle for crates/caspar-gpi (item 180).
//
// Runs the original src/Gpi/gpio-client.cpp through the random cases that
// crates/caspar-gpi/tests/differential.rs writes: each case is a script for
// a GPI box on its own pseudo-terminal (noise, partial frames, fast toggles,
// GPI subscriptions changing, GPO pulses, port-count questions, the box
// going quiet and coming back). It prints, per case, what the box received
// ([wire]), what the client reported ([events], with the "Unsubsribed GPI
// event" lines the original prints to stdout in their place) and what the
// calls returned ([calls]). The Rust test runs the same scripts and must
// print the same.
//
// Cases run in parallel, one device and one pty each.
//
// Build and run: oracle/gpi/differential.sh /path/to/casparcg-client

#include "gpio-client.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <iostream>
#include <mutex>
#include <pty.h>
#include <sstream>
#include <streambuf>
#include <string>
#include <termios.h>
#include <thread>
#include <unistd.h>
#include <vector>

namespace
{
    using clock_type = std::chrono::steady_clock;

    // The sentinel GPI port: byte 0x7f, which the noise never contains.
    const char SENTINEL = 0x7f;
    const int SENTINEL_PORT = 0x7f - '0';
    const int SETTLE_MS = 150;

    struct Case
    {
        std::string name;
        std::vector<std::vector<std::string>> steps;
    };

    struct Run
    {
        const Case *c = nullptr;
        std::mutex mu;
        std::condition_variable cv;
        std::vector<std::string> wire, events, calls;
        clock_type::time_point last_wire = clock_type::now();
        bool answering = true;
        bool owe_ack = false;
        bool stopping = false;
        unsigned sent = 0; // bytes the box sent on this connection
        char reply_i = '0', reply_o = '0';
        int master_fd = -1;
        std::string stdout_line;
        std::string failure;
    };

    thread_local Run *tl_run = nullptr;

    // std::cout is shared by every device's IO thread; each thread knows its
    // run from the connection listener, which `run()` calls before anything
    // else on that thread.
    class RoutingBuf : public std::streambuf
    {
    protected:
        int overflow(int ch) override
        {
            if (ch == EOF)
                return 0;
            Run *r = tl_run;
            if (!r)
                return ch;
            if (ch == '\n')
            {
                const std::string prefix = "Unsubsribed GPI event on port ";
                std::string line;
                line.swap(r->stdout_line);
                std::lock_guard<std::mutex> lock(r->mu);
                if (line.compare(0, prefix.size(), prefix) == 0)
                    r->events.push_back("unsubscribed " + line.substr(prefix.size()));
                else
                    r->events.push_back("stdout " + line);
                r->cv.notify_all();
            }
            else
                r->stdout_line.push_back(char(ch));
            return ch;
        }
    };

    std::string escape(const char *bytes, size_t n)
    {
        std::string out;
        for (size_t i = 0; i < n; ++i)
        {
            unsigned char b = bytes[i];
            if (b >= 0x21 && b < 0x7f && b != '\\')
                out.push_back(char(b));
            else
            {
                char buf[8];
                std::snprintf(buf, sizeof buf, "\\x%02x", b);
                out += buf;
            }
        }
        return out;
    }

    std::string unhex(const std::string &hex)
    {
        std::string out;
        for (size_t i = 0; i + 1 < hex.size(); i += 2)
            out.push_back(char(std::stoi(hex.substr(i, 2), nullptr, 16)));
        return out;
    }

    void fail(Run &r, const std::string &why)
    {
        std::cerr << r.c->name << ": " << why << "\nwire:";
        for (auto &w : r.wire)
            std::cerr << " " << w;
        std::cerr << "\nevents:";
        for (auto &e : r.events)
            std::cerr << " [" << e << "]";
        std::cerr << std::endl;
        std::_Exit(2);
    }

    template <class Pred>
    void wait_for(Run &r, const std::string &what, Pred pred)
    {
        std::unique_lock<std::mutex> lock(r.mu);
        if (!r.cv.wait_for(lock, std::chrono::seconds(20), [&] { return pred(); }))
        {
            lock.release();
            fail(r, "timed out waiting for " + what);
        }
    }

    size_t count_events(Run &r, const std::string &text)
    {
        return size_t(std::count(r.events.begin(), r.events.end(), text));
    }

    size_t count_prefix(Run &r, const std::string &prefix)
    {
        return size_t(std::count_if(r.events.begin(), r.events.end(),
                                    [&](const std::string &e) { return e.compare(0, prefix.size(), prefix) == 0; }));
    }

    // Under r.mu.
    void raw_write(Run &r, const char *bytes, size_t n)
    {
        if (n == 0)
            return;
        if (write(r.master_fd, bytes, n) != ssize_t(n))
            fail(r, "box write failed");
        r.sent += unsigned(n);
        if (r.sent % 4 == 0 && r.owe_ack)
        {
            r.owe_ack = false;
            if (write(r.master_fd, "a!\r\n", 4) != 4)
                fail(r, "box write failed");
            r.sent += 4;
        }
    }

    void box_thread(Run *r)
    {
        char buf[4];
        size_t have = 0;
        for (;;)
        {
            {
                std::lock_guard<std::mutex> lock(r->mu);
                if (r->stopping)
                    return;
            }
            ssize_t n = read(r->master_fd, buf + have, 4 - have);
            if (n <= 0)
            {
                // EIO while the client has the port closed; EAGAIN when idle.
                have = 0;
                std::this_thread::sleep_for(std::chrono::milliseconds(1));
                continue;
            }
            have += size_t(n);
            if (have < 4)
                continue;
            have = 0;
            std::lock_guard<std::mutex> lock(r->mu);
            bool ends = buf[2] == '\r' && buf[3] == '\n';
            std::string two = escape(buf, ends ? 2 : 4);
            if (two == "a?")
            {
                if (r->answering)
                {
                    // Answer only between frames, so the noise stays framed.
                    if (r->sent % 4 == 0)
                        raw_write(*r, "a!\r\n", 4);
                    else
                        r->owe_ack = true;
                }
                continue;
            }
            r->wire.push_back(two);
            r->last_wire = clock_type::now();
            r->cv.notify_all();
            if (two == "i?" || two == "o?")
            {
                char reply[4] = {two[0], two == "i?" ? r->reply_i : r->reply_o, '\r', '\n'};
                if (r->sent % 4 != 0)
                    fail(*r, "count asked while the stream is not framed");
                raw_write(*r, reply, 4);
            }
        }
    }

    gpio::voltage level(const std::string &s) { return s == "H" ? gpio::HIGH : gpio::LOW; }

    void run_case(Run &r)
    {
        int slave_fd = -1;
        char name[256];
        if (openpty(&r.master_fd, &slave_fd, name, nullptr, nullptr) != 0)
            fail(r, "openpty");
        struct termios t;
        tcgetattr(r.master_fd, &t);
        cfmakeraw(&t);
        tcsetattr(r.master_fd, TCSANOW, &t);
        close(slave_fd);
        fcntl(r.master_fd, F_SETFL, fcntl(r.master_fd, F_GETFL) | O_NONBLOCK);

        std::thread box(box_thread, &r);
        std::vector<gpio::gpo_trigger::ptr> slots;
        size_t connected = 0, disconnected = 1, sentinels = 0;
        bool sentinel_level = false;
        {
            Run *rp = &r;
            gpio::gpio_device::ptr device = gpio::serial_port_device::create(
                name, 115200, [rp](bool state) {
                    tl_run = rp;
                    std::lock_guard<std::mutex> lock(rp->mu);
                    rp->events.push_back(std::string("connection ") + (state ? "1" : "0"));
                    rp->cv.notify_all();
                });
            device->setup_gpi_tally(SENTINEL_PORT, gpio::LOW, [rp](bool on) {
                std::lock_guard<std::mutex> lock(rp->mu);
                rp->events.push_back("tally " + std::to_string(SENTINEL_PORT) + (on ? " 1" : " 0"));
                rp->cv.notify_all();
            });

            for (const auto &step : r.c->steps)
            {
                const std::string &op = step[0];
                if (op == "reply")
                {
                    std::lock_guard<std::mutex> lock(r.mu);
                    r.reply_i = unhex(step[1])[0];
                    r.reply_o = unhex(step[2])[0];
                }
                else if (op == "gpi_pulse" || op == "gpi_tally")
                {
                    int port = std::stoi(step[1]);
                    std::string tag = op == "gpi_pulse" ? "gpi " : "tally ";
                    if (op == "gpi_pulse")
                        device->setup_gpi_pulse(port, level(step[2]), [rp, port] {
                            std::lock_guard<std::mutex> lock(rp->mu);
                            rp->events.push_back("gpi " + std::to_string(port));
                            rp->cv.notify_all();
                        });
                    else
                        device->setup_gpi_tally(port, level(step[2]), [rp, port](bool on) {
                            std::lock_guard<std::mutex> lock(rp->mu);
                            rp->events.push_back("tally " + std::to_string(port) + (on ? " 1" : " 0"));
                            rp->cv.notify_all();
                        });
                }
                else if (op == "gpi_stop")
                    device->stop_gpi(std::stoi(step[1]));
                else if (op == "gpo")
                {
                    size_t slot = std::stoul(step[1]);
                    if (slot != slots.size())
                        fail(r, "slots must be numbered in order");
                    slots.push_back(device->setup_gpo_pulse(std::stoi(step[2]), level(step[3]), std::stoi(step[4])));
                }
                else if (op == "fire")
                {
                    size_t slot = std::stoul(step[1]);
                    std::string result = "ok";
                    try
                    {
                        slots.at(slot)->fire();
                    }
                    catch (const gpio::gpo_handle_expired &)
                    {
                        result = "expired";
                    }
                    std::lock_guard<std::mutex> lock(r.mu);
                    r.calls.push_back("fire " + step[1] + " " + result);
                }
                else if (op == "connect")
                {
                    ++connected;
                    wait_for(r, "connection", [&] { return count_events(r, "connection 1") >= connected; });
                }
                else if (op == "send")
                {
                    std::string bytes = unhex(step[1]);
                    std::lock_guard<std::mutex> lock(r.mu);
                    raw_write(r, bytes.data(), bytes.size());
                }
                else if (op == "pause")
                    std::this_thread::sleep_for(std::chrono::milliseconds(std::stoi(step[1])));
                else if (op == "sync")
                {
                    sentinel_level = !sentinel_level;
                    char frame[4] = {SENTINEL, sentinel_level ? '1' : '0', '\r', '\n'};
                    {
                        std::lock_guard<std::mutex> lock(r.mu);
                        if (r.sent % 4 != 0)
                            fail(r, "sync while the stream is not framed");
                        raw_write(r, frame, 4);
                    }
                    ++sentinels;
                    std::string prefix = "tally " + std::to_string(SENTINEL_PORT) + " ";
                    wait_for(r, "sentinel", [&] { return count_prefix(r, prefix) >= sentinels; });
                }
                else if (op == "settle")
                {
                    // Quiet for SETTLE_MS, counted from now at the earliest: a
                    // frame asked for just now may not have been written yet.
                    const auto start = clock_type::now();
                    for (;;)
                    {
                        {
                            std::lock_guard<std::mutex> lock(r.mu);
                            if (clock_type::now() - std::max(r.last_wire, start) >= std::chrono::milliseconds(SETTLE_MS))
                                break;
                        }
                        std::this_thread::sleep_for(std::chrono::milliseconds(10));
                    }
                }
                else if (op == "count")
                {
                    int n = step[1] == "gpi" ? device->get_num_gpi_ports() : device->get_num_gpo_ports();
                    std::lock_guard<std::mutex> lock(r.mu);
                    r.calls.push_back("count " + step[1] + " " + std::to_string(n));
                }
                else if (op == "drop")
                {
                    {
                        std::lock_guard<std::mutex> lock(r.mu);
                        r.answering = false;
                        r.owe_ack = false;
                    }
                    ++disconnected;
                    wait_for(r, "disconnect", [&] { return count_events(r, "connection 0") >= disconnected; });
                }
                else if (op == "restore")
                {
                    {
                        std::lock_guard<std::mutex> lock(r.mu);
                        r.answering = true;
                        r.sent = 0;
                    }
                    ++connected;
                    wait_for(r, "reconnect", [&] { return count_events(r, "connection 1") >= connected; });
                }
                else
                    fail(r, "unknown step " + op);
            }
        }
        {
            std::lock_guard<std::mutex> lock(r.mu);
            r.stopping = true;
        }
        box.join();
        close(r.master_fd);
    }

    std::vector<Case> read_cases(const char *path)
    {
        std::ifstream in(path);
        std::vector<Case> cases;
        std::string line;
        while (std::getline(in, line))
        {
            if (line.empty() || line[0] == '#')
                continue;
            std::istringstream words(line);
            std::vector<std::string> step;
            std::string w;
            while (words >> w)
                step.push_back(w);
            if (step[0] == "case")
                cases.push_back(Case{step[1], {}});
            else if (step[0] != "end")
                cases.back().steps.push_back(step);
        }
        return cases;
    }
}

int main(int argc, char **argv)
{
    if (argc < 2)
    {
        std::cerr << "usage: differential_oracle <cases file>" << std::endl;
        return 1;
    }
    std::vector<Case> cases = read_cases(argv[1]);
    std::vector<Run> runs(cases.size());
    for (size_t i = 0; i < cases.size(); ++i)
        runs[i].c = &cases[i];

    RoutingBuf routing;
    std::streambuf *real_cout = std::cout.rdbuf(&routing);

    unsigned parallel = std::max(2u, std::thread::hardware_concurrency());
    if (const char *p = std::getenv("GPI_PARALLEL"))
        parallel = unsigned(std::max(1, std::atoi(p)));
    std::atomic<size_t> next{0};
    std::vector<std::thread> workers;
    for (unsigned w = 0; w < parallel; ++w)
        workers.emplace_back([&] {
            for (size_t i; (i = next++) < runs.size();)
                run_case(runs[i]);
        });
    for (auto &w : workers)
        w.join();

    std::cout.rdbuf(real_cout);
    for (Run &r : runs)
    {
        std::cout << "case " << r.c->name << "\n[wire]\n";
        for (auto &l : r.wire)
            std::cout << l << "\n";
        std::cout << "[events]\n";
        for (auto &l : r.events)
            std::cout << l << "\n";
        std::cout << "[calls]\n";
        for (auto &l : r.calls)
            std::cout << l << "\n";
    }
    return 0;
}
