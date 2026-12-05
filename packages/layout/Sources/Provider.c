// Every function of NitroUI's layout provider contract (NitroLayout/Layout.h) is defined by the Rust
// engine in NucssEngine.xcframework, except NLNodeFromHandle and NLNullNode, which NitroUI's
// common NitroLayout library defines. A SwiftPM library product needs a source target; this is it.

#include <NitroLayout/Layout.h>
#include <nucss_engine.h>
