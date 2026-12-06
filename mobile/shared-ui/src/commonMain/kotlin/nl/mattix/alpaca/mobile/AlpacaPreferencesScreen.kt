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
    currentSkin: String,
    topPadding: Dp,
    bottomPadding: Dp,
    onSelectSkin: (String) -> Unit,
    onClose: () -> Unit,
    onEffect: (MobileEffect) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val scope = rememberCoroutineScope()
    var route by remember { mutableStateOf<PrefsRoute>(PrefsRoute.Root) }
    var sources by remember(bridge) { mutableStateOf(bridge.sourcesVm()) }
    var settings by remember(bridge) { mutableStateOf(bridge.settingsVm()) }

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

                PrefsRoute.Skins, PrefsRoute.Sources -> PrefsRoute.Root
                is PrefsRoute.SourceDetail -> PrefsRoute.Sources
            }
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
                                summary = if (currentSkin == "modern") "Walkit Modern" else "Walkit Classic",
                                tag = "prefs.open.skins",
                                selected = false,
                                onClick = { route = PrefsRoute.Skins },
                            )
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
                        }
                    }

                    PrefsRoute.Skins -> {
                        AlpacaPrefsSection("Built-in Skins")
                        AlpacaPrefsGroup {
                            AlpacaPrefsRadioRow(
                                title = "Walkit Classic",
                                summary = "Classic Winamp 2.x stacked skin",
                                selected = currentSkin != "modern",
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
