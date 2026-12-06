// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private sealed interface PrefsRoute {
    data object Root : PrefsRoute

    data object Skins : PrefsRoute

    data object OnlineSkins : PrefsRoute

    data object Effects : PrefsRoute

    data object Sources : PrefsRoute

    data class SourceDetail(val id: String) : PrefsRoute
}

/**
 * Shared 120 Hz Preferences & Music Sources screen in `commonMain`, driven by [MobileCoreBridge]
 * (`core/mobile` in Rust). Runs identically on iOS (Metal) and Android (Vulkan).
 */
@Composable
fun AlpacaPreferencesScreen(
    bridge: MobileCoreBridge,
    museumBridge: SkinMuseumBridge,
    currentSkin: String,
    topPadding: Dp,
    bottomPadding: Dp,
    onSelectSkin: (String) -> Unit,
    onClose: () -> Unit,
    onEffect: (MobileEffect) -> Unit,
    modifier: Modifier = Modifier,
    onImportLocalMusic: (() -> Unit)? = null,
    onImportSkinFile: (() -> Unit)? = null,
    onImportLuaPlugin: (() -> Unit)? = null,
    rackBridge: DspRackBridge? = null,
    toolsBridge: PlayerToolsBridge? = null,
    initialEffects: Boolean = false,
) {
    val palette = LocalAlpacaPalette.current
    val scope = rememberCoroutineScope()
    var route by remember(initialEffects) {
        mutableStateOf<PrefsRoute>(if (initialEffects && rackBridge != null) PrefsRoute.Effects else PrefsRoute.Root)
    }
    var sources by remember(bridge) { mutableStateOf(bridge.sourcesVm()) }
    var settings by remember(bridge) { mutableStateOf(bridge.settingsVm()) }
    var installedSkins by remember(museumBridge) { mutableStateOf(museumBridge.installedSkins()) }
    var crossfadeOn by remember(toolsBridge) { mutableStateOf(toolsBridge?.crossfade() ?: false) }
    var aboutOpen by remember { mutableStateOf(false) }

    fun send(action: MobileAction) {
        scope.launch {
            val (nextSources, nextSettings, effects) =
                withContext(Dispatchers.Default) {
                    val res = bridge.dispatch(action)
                    Triple(bridge.sourcesVm(), bridge.settingsVm(), res.effects)
                }
            sources = nextSources
            settings = nextSettings
            effects.forEach(onEffect)
        }
    }

    val title =
        when (val r = route) {
            PrefsRoute.Root -> "Preferences"
            PrefsRoute.Skins -> "Skins"
            PrefsRoute.OnlineSkins -> "Online Skins Museum"
            PrefsRoute.Effects -> "Effects & EQ"
            PrefsRoute.Sources -> "Music Sources"
            is PrefsRoute.SourceDetail -> sources.added.firstOrNull { it.id == r.id }?.name ?: "Music Source"
        }

    fun goBack() {
        route =
            when (route) {
                PrefsRoute.Root -> {
                    onClose()
                    PrefsRoute.Root
                }

                PrefsRoute.Skins, PrefsRoute.Sources, PrefsRoute.Effects -> PrefsRoute.Root
                PrefsRoute.OnlineSkins -> PrefsRoute.Skins
                is PrefsRoute.SourceDetail -> PrefsRoute.Sources
            }
    }

    val activeSkinLabel =
        when (currentSkin) {
            "modern" -> "Walkit Modern"
            "classic" -> "Walkit Classic"
            else -> installedSkins.firstOrNull { it.id == currentSkin }?.name ?: "Custom Skin"
        }

    Column(modifier = modifier.fillMaxSize().background(palette.window)) {
        AlpacaPrefsTopBar(
            title = title,
            deeper = route != PrefsRoute.Root,
            backDescription = "Back",
            topPadding = topPadding,
            onBack = ::goBack,
            onClose = onClose,
        )

        AnimatedContent(
            targetState = route,
            transitionSpec = {
                val forward = targetState != PrefsRoute.Root
                if (forward) {
                    (slideInHorizontally { it / 4 } + fadeIn()) togetherWith (slideOutHorizontally { -it / 4 } + fadeOut())
                } else {
                    (slideInHorizontally { -it / 4 } + fadeIn()) togetherWith (slideOutHorizontally { it / 4 } + fadeOut())
                }
            },
            modifier = Modifier.weight(1f),
            label = "prefsRoute",
        ) { active ->
            if (active == PrefsRoute.OnlineSkins) {
                AlpacaOnlineSkinsScreen(
                    museumBridge = museumBridge,
                    installedIds = installedSkins.mapTo(HashSet()) { it.id },
                    bottomPadding = bottomPadding,
                    onSkinInstalled = { installed ->
                        installedSkins = museumBridge.installedSkins()
                        onSelectSkin(installed.id)
                        onClose()
                    },
                    onSelectInstalled = { id ->
                        onSelectSkin(id)
                        onClose()
                    },
                )
            } else if (active == PrefsRoute.Effects && rackBridge != null) {
                AlpacaRackScreen(
                    rackBridge = rackBridge,
                    bottomPadding = bottomPadding,
                )
            } else {
                Column(
                    modifier =
                        Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(horizontal = 16.dp)
                            .padding(bottom = bottomPadding + 28.dp),
                ) {
                    when (active) {
                        PrefsRoute.Root -> {
                            AlpacaPrefsSection("Player")
                            AlpacaPrefsGroup {
                                AlpacaPrefsNavRow(
                                    title = "Skins",
                                    summary = activeSkinLabel,
                                    tag = "prefs.open.skins",
                                    selected = false,
                                    onClick = { route = PrefsRoute.Skins },
                                )
                                if (rackBridge != null) {
                                    AlpacaPrefsNavRow(
                                        title = "Effects & EQ",
                                        summary = "11 DSP effects & 10-band EQ presets",
                                        tag = "prefs.open.effects",
                                        selected = false,
                                        onClick = { route = PrefsRoute.Effects },
                                    )
                                }
                            AlpacaPrefsNavRow(
                                title = "Music Sources",
                                summary =
                                    if (sources.added.isEmpty()) {
                                        "Add built-in music servers"
                                    } else {
                                        "${sources.added.size} configured"
                                    },
                                tag = "prefs.open.sources",
                                selected = false,
                                onClick = { route = PrefsRoute.Sources },
                            )
                            if (onImportLocalMusic != null) {
                                AlpacaPrefsNavRow(
                                    title = "Local Music",
                                    summary = "Import audio files or folders from Files",
                                    tag = "prefs.import.local_music",
                                    selected = false,
                                    onClick = onImportLocalMusic,
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        AlpacaPrefsSection("Playback")
                        AlpacaPrefsGroup {
                            AlpacaPrefsSwitchRow(
                                title = "Shuffle",
                                summary = "Play tracks in random order",
                                checked = settings.shuffle,
                                tag = "prefs.shuffle",
                                onChange = { on -> send(MobileAction.SetSetting("shuffle", on.toString())) },
                            )
                            if (toolsBridge != null) {
                                AlpacaPrefsSwitchRow(
                                    title = "Crossfade",
                                    summary = "Smoothly blend between consecutive tracks",
                                    checked = crossfadeOn,
                                    tag = "prefs.crossfade",
                                    onChange = { on ->
                                        crossfadeOn = on
                                        toolsBridge.setCrossfade(on)
                                    },
                                )
                            }
                        }

                        if (onImportLuaPlugin != null) {
                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsSection("Plugins")
                            AlpacaPrefsGroup {
                                AlpacaPrefsNavRow(
                                    title = "Import DSP Plugin (.lua)",
                                    summary = "Load a custom Lua effect into the Effects Rack",
                                    tag = "prefs.import.lua_plugin",
                                    selected = false,
                                    onClick = onImportLuaPlugin,
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        AlpacaPrefsSection("About")
                        AlpacaPrefsGroup {
                            AlpacaPrefsNavRow(
                                title = "About Alpaca",
                                summary = "Version, license & shared Rust engine",
                                tag = "prefs.open.about",
                                selected = false,
                                onClick = { aboutOpen = true },
                            )
                        }
                    }

                    PrefsRoute.Skins -> {
                        AlpacaPrefsSection("Online Museum")
                        AlpacaPrefsGroup {
                            AlpacaPrefsNavRow(
                                title = "Browse Online Skins Museum",
                                summary = "Search & install 100,000+ classic Winamp skins",
                                tag = "prefs.open.online_skins",
                                selected = false,
                                onClick = { route = PrefsRoute.OnlineSkins },
                            )
                            if (onImportSkinFile != null) {
                                AlpacaPrefsNavRow(
                                    title = "Import Skin File (.wsz / .wal)",
                                    summary = "Load a Classic or Modern skin from Files",
                                    tag = "prefs.import.skin_file",
                                    selected = false,
                                    onClick = onImportSkinFile,
                                )
                            }
                        }

                        if (installedSkins.isNotEmpty()) {
                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsSection("Installed Skins")
                            AlpacaPrefsGroup {
                                installedSkins.forEach { skin ->
                                    AlpacaPrefsRadioRow(
                                        title = skin.name,
                                        summary = skin.filename,
                                        selected = currentSkin == skin.id,
                                        tag = "prefs.skin.${skin.md5}",
                                        onSelect = { onSelectSkin(skin.id) },
                                    )
                                }
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        AlpacaPrefsSection("Built-in Skins")
                        AlpacaPrefsGroup {
                            AlpacaPrefsRadioRow(
                                title = "Walkit Classic",
                                summary = "Classic Winamp 2.x stacked skin",
                                selected = currentSkin == "classic",
                                tag = "prefs.skin.classic",
                                onSelect = { onSelectSkin("classic") },
                            )
                            AlpacaPrefsRadioRow(
                                title = "Walkit Modern",
                                summary = "Modern Winamp 3/5 WAL skin",
                                selected = currentSkin == "modern",
                                tag = "prefs.skin.modern",
                                onSelect = { onSelectSkin("modern") },
                            )
                        }
                    }

                    PrefsRoute.OnlineSkins, PrefsRoute.Effects -> Unit

                    PrefsRoute.Sources -> {
                        AlpacaPrefsSection("Configured")
                        if (sources.added.isEmpty()) {
                            Text(
                                text = "No music sources added yet.",
                                color = palette.dim,
                                fontSize = AlpacaTokens.Type.rowSubtitle,
                                modifier = Modifier.padding(vertical = 8.dp),
                            )
                        } else {
                            AlpacaPrefsGroup {
                                sources.added.forEach { src ->
                                    AlpacaPrefsNavRow(
                                        title = src.name,
                                        summary = src.accountName ?: if (src.signedIn) "Signed in" else "Not signed in",
                                        tag = "prefs.source.${src.id}",
                                        selected = false,
                                        onClick = { route = PrefsRoute.SourceDetail(src.id) },
                                    )
                                }
                            }
                        }

                        if (sources.addable.isNotEmpty()) {
                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsSection("Add a Source")
                            AlpacaPrefsGroup {
                                sources.addable.forEach { item ->
                                    AlpacaPrefsNavRow(
                                        title = item.name,
                                        summary = "",
                                        tag = "prefs.add.${item.id}",
                                        selected = false,
                                        onClick = {
                                            send(MobileAction.AddSource(item.id))
                                            route = PrefsRoute.SourceDetail(item.id)
                                        },
                                    )
                                }
                            }
                        }
                    }

                    is PrefsRoute.SourceDetail -> {
                        val src = sources.added.firstOrNull { it.id == active.id }
                        if (src != null) {
                            BuiltinSourceSettingsContent(
                                signedIn = src.signedIn,
                                accountName = src.accountName,
                                fields = src.signInFields,
                                settings = src.settings,
                                busy = false,
                                statusNote = null,
                                error = null,
                                onFormSignIn = { pairs ->
                                    send(
                                        MobileAction.SignInForm(
                                            id = src.id,
                                            fields = pairs.map { (k, v) -> listOf(k, v) },
                                        ),
                                    )
                                },
                                onFlowSignInStart = {},
                                onFlowSignInCancel = {},
                                onSignOut = { send(MobileAction.SignOut(src.id)) },
                                onSetSetting = { key, value -> send(MobileAction.SetSourceSetting(src.id, key, value)) },
                                onRemove = {
                                    send(MobileAction.RemoveSource(src.id))
                                    route = PrefsRoute.Sources
                                },
                            )
                        }
                    }
                }
                }
            }
        }
    }

    if (aboutOpen) {
        AlpacaAboutDialog(onDismiss = { aboutOpen = false })
    }
}
