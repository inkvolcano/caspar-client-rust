// Stand-in for the client's EventManager: AutoLoopController fires its
// countdown events here and the oracle writes them down.
#pragma once

#include "Events/Rundown/AutoLoopCountdownEvent.h"

#include <functional>

class EventManager
{
    public:
        static EventManager& getInstance()
        {
            static EventManager instance;
            return instance;
        }

        void fireAutoLoopCountdownEvent(const AutoLoopCountdownEvent& event)
        {
            if (this->onCountdown)
                this->onCountdown(event);
        }

        std::function<void(const AutoLoopCountdownEvent&)> onCountdown;
};
