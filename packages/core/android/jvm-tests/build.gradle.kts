plugins {
  kotlin("jvm") version "2.2.0"
}

kotlin {
  jvmToolchain(17)
  sourceSets.named("main") {
    kotlin {
      // Platform-independent paint, motion and utility sources (without `android.*`), read from canonical native/paint/.
      srcDir("../../../../native/paint/android/src/main/java/com/nucss/paint")
      srcDir("../../../../native/paint/android/src/main/java/com/nucss/motion")
      srcDir("../../../../native/paint/android/src/main/java/com/nucss/util")
      // Platform-independent Android accessibility mapping (`a11y/AccessibilitySpec.kt`)
      // and public compatibility alias (`paint/CompatAliases.kt`).
      srcDir("../src/main/java/com/margelo/nitro/css/a11y")
      srcDir("../src/main/java/com/margelo/nitro/css/paint")
      // Platform-independent `@nucss/rn` Android inline-prop & hit-mode logic.
      srcDir("../../../rn/android/src/main/java/com/nucss/rn")
      srcDir("../../../rn-lite/android/src/main/java/com/nucss/rnlite")
      // Explicit allow-list because `com/nucss/{paint,motion}` also holds Android-dependent UI files.
      // Add any new pure-JVM file under `com/nucss/{paint,motion,util}` here so JVM tests compile it.
      include(
        // Pure JVM paint files (no android.*)
        "Backgrounds.kt",
        "BorderPieces.kt",
        "BoxGeometry.kt",
        "BoxPaths.kt",
        "BoxSpec.kt",
        "CacheStabilityGate.kt",
        "Codes.kt",
        "ColorMath.kt",
        "CssHitTarget.kt",
        "DropShadowPlan.kt",
        "FilterDrawn.kt",
        "FontMatch.kt",
        "GradientCacheKey.kt",
        "InlineCascade.kt",
        "MaskKey.kt",
        "MaterialRoles.kt",
        "ShadowPaths.kt",
        "ShadowSlices.kt",
        "TransformMath.kt",
        "WireValues.kt",
        // Pure JVM motion files (no android.*)
        "MotionCurves.kt",
        "MotionRecords.kt",
        "MotionSchedule.kt",
        "MotionTiming.kt",
        "StyleMix.kt",
        "TransformMix.kt",
        "ViewMotion.kt",
        // Pure JVM util, a11y, rn inline-props, and compatibility alias
        "WeakRegistry.kt",
        "AccessibilitySpec.kt",
        "CompatAliases.kt",
        "CssInlineProps.kt",
        "PreallocOwners.kt",
      )
    }
  }
}

dependencies {
  testImplementation(kotlin("test-junit"))
  testImplementation("junit:junit:4.13.2")
}

tasks.test {
  // The color vectors Rust writes (crates/css-compiler/tests/color_vectors.rs).
  systemProperty(
    "nuc.color.vectors",
    rootDir.resolve("../../../../crates/css-compiler/tests/vectors").canonicalPath,
  )
  // The style value records Rust writes (crates/css-paint/src/tests/vectors.rs).
  systemProperty(
    "nuc.style.vectors",
    rootDir.resolve("../../../../crates/css-paint/tests/vectors").canonicalPath,
  )
  // The font matcher's cases (also run by ios/Paint/Tests/FontMatchTests.swift).
  systemProperty("nuc.font.vectors", rootDir.resolve("../../test/vectors").canonicalPath)
  // The motion vectors Rust writes (crates/css-motion/tests/vectors.rs).
  systemProperty(
    "nuc.motion.vectors",
    rootDir.resolve("../../../../crates/css-motion/tests/vectors").canonicalPath,
  )
  testLogging {
    events("passed", "failed", "skipped")
    exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
  }
  addTestListener(object : TestListener {
    override fun beforeSuite(suite: TestDescriptor) {}
    override fun beforeTest(testDescriptor: TestDescriptor) {}
    override fun afterTest(testDescriptor: TestDescriptor, result: TestResult) {}
    override fun afterSuite(suite: TestDescriptor, result: TestResult) {
      if (suite.parent == null) {
        println(
          "Tests: ${result.testCount}, passed: ${result.successfulTestCount}, failed: ${result.failedTestCount}, " +
            "skipped: ${result.skippedTestCount} (${result.resultType})",
        )
      }
    }
  })
}
