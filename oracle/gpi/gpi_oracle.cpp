// Runs the original src/Gpi/gpio-client.cpp against a scripted GPI box on a
// pseudo-terminal and prints what the box received and what the client
// reported. crates/caspar-gpi/tests/pty_oracle.rs runs the same script
// against the Rust port and compares with the golden file this writes.
//
// Build and run: oracle/gpi/run.sh /path/to/casparcg-client > oracle/gpi/golden.txt

#include "gpio-client.h"

#include <condition_variable>
#include <cstdio>
#include <cstring>
#include <errno.h>
#include <fcntl.h>
#include <functional>
#include <iostream>
#include <mutex>
#include <sstream>
#include <pty.h>
#include <string>
#include <termios.h>
#include <thread>
#include <unistd.h>
#include <vector>

namespace
{
    std::mutex mu;
    std::condition_variable cv;
    std::vector<std::string> wire;
    std::vector<std::string> events;
    bool answering = true;
    bool stopping = false;
    int master_fd = -1;

    void log_event(const std::string &line)
    {
        std::lock_guard<std::mutex> lock(mu);
        events.push_back(line);
        cv.notify_all();
    }

    template <class Pred>
    void wait_for(Pred pred)
    {
        std::unique_lock<std::mutex> lock(mu);
        if (!cv.wait_for(lock, std::chrono::seconds(20), pred))
        {
            std::cerr << "timed out; wire " << wire.size() << ", events " << events.size() << std::endl;
            std::exit(2);
        }
    }

    void wait_wire(size_t n) { wait_for([n] { return wire.size() >= n; }); }
    void wait_events(size_t n) { wait_for([n] { return events.size() >= n; }); }

    void box_send(const char *two)
    {
        char buf[4] = {two[0], two[1], '\r', '\n'};
        if (write(master_fd, buf, 4) != 4)
            std::exit(3);
    }

    void box_thread()
    {
        char buf[4];
        size_t have = 0;
        for (;;)
        {
            {
                std::lock_guard<std::mutex> lock(mu);
                if (stopping)
                    return;
            }
            ssize_t n = read(master_fd, buf + have, 4 - have);
            if (n <= 0)
            {
                // EIO while the client has the port closed; EAGAIN when idle.
                have = 0;
                std::this_thread::sleep_for(std::chrono::milliseconds(2));
                continue;
            }
            have += n;
            if (have < 4)
                continue;
            have = 0;
            std::string two(buf, 2);
            bool answer;
            {
                std::lock_guard<std::mutex> lock(mu);
                answer = answering;
                if (two != "a?")
                    wire.push_back(two);
                cv.notify_all();
            }
            if (two == "a?" && answer)
                box_send("a!");
            else if (two == "i?")
                box_send("i8");
            else if (two == "o?")
                box_send("o4");
        }
    }
}

int main()
{
    int slave_fd = -1;
    char name[256];
    if (openpty(&master_fd, &slave_fd, name, nullptr, nullptr) != 0)
        return 1;
    struct termios t;
    tcgetattr(master_fd, &t);
    cfmakeraw(&t);
    tcsetattr(master_fd, TCSANOW, &t);
    close(slave_fd);
    fcntl(master_fd, F_SETFL, fcntl(master_fd, F_GETFL) | O_NONBLOCK);

    std::thread box(box_thread);

    // The original prints unsubscribed GPI events to stdout; capture them.
    std::ostringstream captured;
    std::streambuf *real_cout = std::cout.rdbuf(captured.rdbuf());

    {
        gpio::gpio_device::ptr device = gpio::serial_port_device::create(
            name, 115200, [](bool state) { log_event(std::string("connection ") + (state ? "1" : "0")); });

        // Step 1: set up before the box has answered.
        gpio::gpo_trigger::ptr gpo2 = device->setup_gpo_pulse(2, gpio::LOW, 50);
        gpio::gpo_trigger::ptr gpo3 = device->setup_gpo_pulse(3, gpio::HIGH, 50);
        device->setup_gpi_pulse(1, gpio::LOW, [] { log_event("gpi 1"); });
        device->setup_gpi_pulse(4, gpio::HIGH, [] { log_event("gpi 4"); });
        device->setup_gpi_tally(5, gpio::LOW, [](bool on) { log_event(std::string("tally 5 ") + (on ? "1" : "0")); });

        // Step 2: handshake; silence is written again on connect.
        wait_events(2);
        wait_wire(4);

        // Step 3: two queued pulses on 2, then one on 3.
        gpo2->fire();
        gpo2->fire();
        wait_wire(8);
        gpo3->fire();
        wait_wire(10);

        // Step 4: GPI edges and tally levels; 7 is not listened to.
        for (const char *f : {"11", "10", "40", "41", "40", "51", "50", "71"})
            box_send(f);
        wait_events(6);

        // Step 5: stop listening on 4.
        device->stop_gpi(4);
        for (const char *f : {"41", "40", "51"})
            box_send(f);
        wait_events(7);

        // Step 6: the box stops answering, then comes back.
        {
            std::lock_guard<std::mutex> lock(mu);
            answering = false;
        }
        wait_events(8);
        {
            std::lock_guard<std::mutex> lock(mu);
            answering = true;
        }
        wait_events(9);
        wait_wire(12);

        // Step 7: port counts, asked once each and then known.
        log_event("num_gpi " + std::to_string(device->get_num_gpi_ports()));
        log_event("num_gpo " + std::to_string(device->get_num_gpo_ports()));
        log_event("num_gpi " + std::to_string(device->get_num_gpi_ports()));

        // Step 8: setting a port up again expires the old handle.
        gpio::gpo_trigger::ptr gpo2b = device->setup_gpo_pulse(2, gpio::LOW, 50);
        std::this_thread::sleep_for(std::chrono::milliseconds(200));
        try
        {
            gpo2->fire();
            log_event("fired");
        }
        catch (const gpio::gpo_handle_expired &)
        {
            log_event("expired");
        }
        gpo2b->fire();
        wait_wire(17);
    }

    {
        std::lock_guard<std::mutex> lock(mu);
        stopping = true;
    }
    box.join();
    std::cout.rdbuf(real_cout);

    std::cout << "[wire]\n";
    for (const std::string &line : wire)
        std::cout << line << "\n";
    std::cout << "[events]\n";
    for (const std::string &line : events)
        std::cout << line << "\n";
    std::cout << "[stdout]\n" << captured.str();
    return 0;
}
