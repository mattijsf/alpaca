// SPDX-License-Identifier: GPL-3.0-or-later

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.detekt)
}

// r27+ is the floor for 16 KB page alignment, required from Android 15
val ndkVersionUsed = "28.2.13676358"
// arm64 is the only first-class target; x86_64 keeps the emulator usable
val abis = listOf("arm64-v8a", "x86_64")
// where cargo's builds go: the library for each ABI, and the one for this machine as a
// resource of the test fixtures
val rustJniLibs = layout.buildDirectory.dir("rust/jniLibs")
val hostResources = layout.buildDirectory.dir("rust/host")
val uniffiKotlinDir = layout.buildDirectory.dir("generated/uniffi/kotlin")

// The core Alpaca shares with its desktop apps (`core/` at the repository's root, in Rust),
// built for Android, and the Kotlin classes that ask it. An Android library because it
// carries the native library; its Kotlin uses no android.* and is tested on the JVM.
android {
    namespace = "nl.mattix.alpaca.core.shared"
    ndkVersion = ndkVersionUsed

    defaultConfig {
        // what a shrinker keeps: the lister the native side calls by name
        consumerProguardFiles("consumer-rules.pro")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += abis }
    }

    // the test fixtures carry the core built for this machine, so JVM unit tests run it
    testFixtures { enable = true }

    // what cargo builds, below: under build/, so nothing made is among the sources
    sourceSets {
        getByName("main").jniLibs.directories.add(rustJniLibs.get().asFile.path)
        getByName("main").kotlin.directories.add(uniffiKotlinDir.get().asFile.path)
        getByName("testFixtures").resources.directories.add(hostResources.get().asFile.path)
    }
}

// The repository's root, where the Rust workspace is: this build is in apps/android.
val repo: File = rootDir.parentFile.parentFile
// rustup's cargo by its path, so another cargo earlier on the PATH (Homebrew's) does not
// pick a toolchain without the Android targets
val cargoHome = File(System.getProperty("user.home"), ".cargo/bin")
val cargo = cargoHome.resolve("cargo").takeIf { it.canExecute() }?.absolutePath ?: "cargo"
// the crates the library is built from; a change in any of them builds it again
val crates =
    listOf(
        "core/android",
        "core/browse",
        "core/connect",
        "core/dev-synth",
        "core/library",
        "core/mobile",
        "core/mobile-ffi",
        "core/shelves",
        "core/tags",
        "core/ui",
        "tools/uniffi-bindgen",
    )
val prodBuild = providers.gradleProperty("prod").map { it.equals("true", ignoreCase = true) }.getOrElse(false)
val mobileFfiFeatureArgs = if (prodBuild) listOf("--no-default-features") else emptyList()

fun Exec.fromTheWorkspace() {
    workingDir = repo
    crates.forEach { inputs.dir(repo.resolve(it)) }
    listOf("Cargo.toml", "Cargo.lock", "rust-toolchain.toml").forEach { inputs.file(repo.resolve(it)) }
    environment("PATH", cargoHome.absolutePath + File.pathSeparator + System.getenv("PATH"))
}

// The SDK this build uses, as Gradle finds it: local.properties first, then the environment.
val sdk: String =
    rootDir
        .resolve("local.properties")
        .takeIf { it.isFile }
        ?.useLines { lines -> lines.firstOrNull { it.startsWith("sdk.dir=") }?.removePrefix("sdk.dir=") }
        ?: System.getenv("ANDROID_HOME")
        ?: System.getenv("ANDROID_SDK_ROOT")
        ?: "${System.getProperty("user.home")}/Library/Android/sdk"
// The NDK the library is linked with: the version named above where the SDK has it, as the
// other native modules use, and else the one the environment names.
val ndk: String =
    File(sdk, "ndk/$ndkVersionUsed").takeIf { it.isDirectory }?.path
        ?: System.getenv("ANDROID_NDK_HOME")
        ?: File(sdk, "ndk/$ndkVersionUsed").path

// `cargo ndk` builds core/android, the JNI library, for each ABI and puts
// libalpaca_android.so where the library is packaged from. It needs the Rust targets for
// Android and cargo-ndk (ENGINEERING.md, Setup).
val cargoBuild =
    tasks.register<Exec>("cargoBuild") {
        group = "build"
        description = "Builds libalpaca_android.so for every ABI with cargo ndk."
        fromTheWorkspace()
        outputs.dir(rustJniLibs)
        val home = System.getProperty("user.home")
        environment("ANDROID_NDK_HOME", ndk)
        // the source paths the compilers write into the library are made relative to the
        // repository and to cargo's folder: as absolute paths they put whoever built it into
        // the APK
        val relative = listOf("${repo.absolutePath}=.", "$home/.cargo=cargo", "$home/.rustup=rustup")
        environment("CARGO_ENCODED_RUSTFLAGS", relative.joinToString("\u001f") { "--remap-path-prefix=$it" })
        environment("CFLAGS", relative.joinToString(" ") { "-ffile-prefix-map=$it" })
        // another NDK or another set of ABIs is another library
        inputs.property("ndk", ndk)
        inputs.property("abis", abis)
        inputs.property("prodBuild", prodBuild)
        commandLine(
            listOf(cargo, "ndk") + abis.flatMap { listOf("-t", it) } +
                listOf(
                    "-o",
                    rustJniLibs.get().asFile.absolutePath,
                    "build",
                    "-p",
                    "alpaca-android",
                    "-p",
                    "alpaca-mobile-ffi",
                    "--release",
                ) + mobileFfiFeatureArgs,
        )
    }

val hostOs = System.getProperty("os.name").lowercase()
val hostFolder =
    when {
        hostOs.startsWith("mac") -> "darwin"
        hostOs.startsWith("linux") -> "linux"
        else -> error("no build of the core for $hostOs")
    }
val hostCpu =
    when (val arch = System.getProperty("os.arch").lowercase()) {
        "aarch64", "arm64" -> "aarch64"
        "amd64", "x86_64" -> "x86_64"
        else -> error("no build of the core for $arch")
    }
val hostExtension = if (hostFolder == "darwin") "dylib" else "so"

val cargoBuildMobileFfiHost =
    tasks.register<Exec>("cargoBuildMobileFfiHost") {
        group = "build"
        description = "Builds alpaca-mobile-ffi for the host so UniFFI can inspect its metadata."
        fromTheWorkspace()
        outputs.file(repo.resolve("target/debug/libalpaca_mobile_ffi.$hostExtension"))
        inputs.property("prodBuild", prodBuild)
        commandLine(listOf(cargo, "build", "-p", "alpaca-mobile-ffi") + mobileFfiFeatureArgs)
    }

val generateMobileUniFFI =
    tasks.register<Exec>("generateMobileUniFFI") {
        group = "build"
        description = "Generates Kotlin UniFFI bindings for alpaca-mobile-ffi."
        dependsOn(cargoBuildMobileFfiHost)
        fromTheWorkspace()
        outputs.dir(uniffiKotlinDir)
        commandLine(
            cargo,
            "run",
            "-p",
            "alpaca-uniffi-bindgen",
            "--",
            "generate",
            "--library",
            repo.resolve("target/debug/libalpaca_mobile_ffi.$hostExtension").absolutePath,
            "--language",
            "kotlin",
            "--out-dir",
            uniffiKotlinDir.get().asFile.absolutePath,
        )
    }

tasks.named("preBuild") { dependsOn(cargoBuild, generateMobileUniFFI) }

// The same library for the machine this builds on, for the test fixtures: a JVM unit test
// has no Android to load libalpaca_android.so from. Named by the JVM's system and
// processor, as HostLibrary looks it up.
val cargoBuildHost =
    tasks.register<Exec>("cargoBuildHost") {
        group = "build"
        description = "Builds the core for this machine with cargo, for the test fixtures."
        fromTheWorkspace()
        outputs.file(repo.resolve("target/release/libalpaca_android.$hostExtension"))
        commandLine(cargo, "build", "-p", "alpaca-android", "--release")
    }
val hostLibrary =
    tasks.register<Copy>("hostLibrary") {
        group = "build"
        description = "Puts the core built for this machine where the test fixtures carry it."
        from(cargoBuildHost)
        into(hostResources.map { it.dir("nl/mattix/alpaca/core/shared/host/$hostFolder-$hostCpu") })
    }
// only what builds the test fixtures needs it: an app is built without
tasks.matching { it.name.startsWith("pre") && it.name.endsWith("TestFixturesBuild") }.configureEach { dependsOn(hostLibrary) }

dependencies {
    api("net.java.dev.jna:jna:${libs.versions.jna.get()}@aar")
    testImplementation(libs.junit)
    // the JVM tests run the core through the fixtures' build for this machine
    testImplementation(testFixtures(project(":core:shared")))

    // that the library packaged for a phone loads and runs there is tested on one
    androidTestImplementation(libs.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.ext.junit)
}
