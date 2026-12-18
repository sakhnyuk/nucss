// The components call the engine's own functions (`nuc_…`), so the app's layout provider must be nucss's. NitroUI's
// CLI links the provider `layoutEngine` names in app.json (as of the last `nitro-ui prepare`) beside this package,
// and Package.swift depends on it; nucss's provider is the module NitroLayoutCss. Without this check the app stops
// at link time with undefined `nuc_…` symbols.
#if !canImport(NitroLayoutCss)
#error("@nucss/nitro-ui needs its own layout engine, and the app is built with another. Set \"layoutEngine\": \"@nucss/nitro-ui/layout\" in app.json, then run `nitro-ui prepare` and build the app again.")
#endif
