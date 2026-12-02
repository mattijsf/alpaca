// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import java.nio.file.Files

/**
 * Loads the core's native library: `libalpaca_android.so` from the app on Android, or, on a
 * plain JVM (a unit test), the build for this machine that the module's test fixtures carry
 * as a resource under `nl/mattix/alpaca/core/shared/host/<system>-<processor>/`, copied to a
 * temporary file first.
 *
 * The library is loaded once per process, however many classes ask for it. Each load from the
 * resources is a new temporary file, and the JVM treats each file as a separate library with
 * its own static state, SQLite's included; JNI could then bind one method of a class to one
 * copy and the next to the other.
 */
internal object HostLibrary {
    private const val NAME = "alpaca_android"

    private val loaded by lazy { loadOnce() }

    fun load() = loaded

    private fun loadOnce() {
        try {
            System.loadLibrary(NAME)
        } catch (e: UnsatisfiedLinkError) {
            if (!fromResources()) throw e
        }
    }

    /** Whether a build for this machine was found among the resources and loaded. */
    private fun fromResources(): Boolean {
        val path = resource() ?: return false
        val bytes = HostLibrary::class.java.getResourceAsStream(path)?.use { it.readBytes() } ?: return false
        val file = Files.createTempFile("lib$NAME", path.substringAfterLast('.').let { ".$it" }).toFile()
        file.deleteOnExit()
        file.writeBytes(bytes)
        System.load(file.absolutePath)
        return true
    }

    /** Where the build for this machine is among the resources; null for a machine there is none for. */
    private fun resource(): String? {
        val os = System.getProperty("os.name").orEmpty().lowercase()
        val system =
            when {
                os.startsWith("mac") -> "darwin" to "dylib"
                os.startsWith("linux") -> "linux" to "so"
                else -> null
            }
        val cpu =
            when (System.getProperty("os.arch").orEmpty().lowercase()) {
                "aarch64", "arm64" -> "aarch64"
                "amd64", "x86_64" -> "x86_64"
                else -> null
            }
        if (system == null || cpu == null) return null
        return "/nl/mattix/alpaca/core/shared/host/${system.first}-$cpu/lib$NAME.${system.second}"
    }
}
