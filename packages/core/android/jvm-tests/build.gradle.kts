plugins {
  kotlin("jvm") version "2.2.0"
}

kotlin {
  jvmToolchain(17)
  sourceSets.named("main") {
    kotlin.srcDir("../src/main/java/com/margelo/nitro/css/paint")
    // The animator's part without `android.*`: records, curves, timing, interpolation, a view's runs.
    kotlin.srcDir("../src/main/java/com/margelo/nitro/css/motion")
    // Small structures without `android.*` (the state observers' registry).
    kotlin.srcDir("../src/main/java/com/margelo/nitro/css/util")
    // Platform-independent Android accessibility mapping (`a11y/AccessibilitySpec.kt`).
    kotlin.srcDir("../src/main/java/com/margelo/nitro/css/a11y")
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
