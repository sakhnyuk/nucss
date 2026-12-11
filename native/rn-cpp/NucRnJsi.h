#pragma once

#include <jsi/jsi.h>

namespace nucss::rnlite {

// Installs the `global.__nucRn` JSI HostObject matching packages/rn-lite/src/nativeRuntime.ts.
void installNucRnJsiObject(
    facebook::jsi::Runtime& runtime,
    bool installFabricEventListener = true);

} // namespace nucss::rnlite
