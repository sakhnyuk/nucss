#pragma once

#include <memory>

#include <react/renderer/uimanager/UIManager.h>

namespace nucss::rnlite {

// Passive async Fabric EventListener for iOS (:active / :focus).
// Enqueues state updates under a leaf mutex and drains on the main queue outside
// EventListenerContainer::mutex_ (eliminates sync commit under RN's lock).
std::shared_ptr<const facebook::react::EventListener> createNucRnEventListener();

// Clears queued events during runtime uninstall / reload.
void resetNucRnEventQueue();

} // namespace nucss::rnlite
