// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Optional landing page when opening [AlpacaPreferencesScreen] directly from a menu entry. */
enum class PrefsStartPage {
    ROOT,
    EFFECTS,
    ONLINE_SKINS,
    SKINS,
    MILKDROP,
}

private sealed interface PrefsRoute {
    data object Root : PrefsRoute

    data object Skins : PrefsRoute

    data object OnlineSkins : PrefsRoute

    data object Effects : PrefsRoute

    data object Milkdrop : PrefsRoute

    data object Plugins : PrefsRoute

    data object Sources : PrefsRoute

    data object Language : PrefsRoute

    data class SourceDetail(val id: String) : PrefsRoute
}

private data class PrefsSnapshot(
    val sources: SourcesVm,
    val settings: SettingsVm,
    val installedSkins: List<InstalledSkinVm>,
    val crossfadeOn: Boolean,
    val playerPrefs: PlayerPrefsVm,
    val userPlugins: List<UserPluginVm>,
    val activeEffectsCount: Int,
    val milkdropSummary: String,
)

/**
 * Shared 120 Hz Preferences screen in `commonMain`, matching Android's `PreferencesScreen.kt`
 * hierarchy: Music Sources first (Local Music + configured sources + add), Sound (Effects & EQ,
 * Crossfade), Look & feel (Skins / Museum, Playback), Plugins, and About Alpaca.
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
    milkdropBridge: MilkdropBridge? = null,
    milkdropRevision: Int = 0,
    onOpenMilkdropFullscreen: (() -> Unit)? = null,
    onMilkdropPreviewBoundsDp: (VisBoundsDp?) -> Unit = {},
    startPage: PrefsStartPage = PrefsStartPage.ROOT,
    onLocaleChanged: ((String) -> Unit)? = null,
) {
    val palette = LocalAlpacaPalette.current
    val s = LocalAlpacaStrings.current
    val scope = rememberCoroutineScope()
    var route by remember(startPage) {
        mutableStateOf<PrefsRoute>(
            when (startPage) {
                PrefsStartPage.EFFECTS -> if (rackBridge != null) PrefsRoute.Effects else PrefsRoute.Root
                PrefsStartPage.ONLINE_SKINS -> PrefsRoute.OnlineSkins
                PrefsStartPage.SKINS -> PrefsRoute.Skins
                PrefsStartPage.MILKDROP -> if (milkdropBridge != null) PrefsRoute.Milkdrop else PrefsRoute.Root
                PrefsStartPage.ROOT -> PrefsRoute.Root
            },
        )
    }
    var sources by remember(bridge) { mutableStateOf(SourcesVm()) }
    var settings by remember(bridge) { mutableStateOf(SettingsVm()) }
    var installedSkins by remember(museumBridge) { mutableStateOf(emptyList<InstalledSkinVm>()) }
    var crossfadeOn by remember(toolsBridge) { mutableStateOf(false) }
    var playerPrefs by remember(toolsBridge) { mutableStateOf(PlayerPrefsVm()) }
    var userPlugins by remember(toolsBridge) { mutableStateOf(emptyList<UserPluginVm>()) }
    var activeEffectsCount by remember(rackBridge) { mutableIntStateOf(0) }
    var milkdropSummary by remember(milkdropBridge) { mutableStateOf("Milkdrop") }
    var confirmingRemovePlugin by remember { mutableStateOf<UserPluginVm?>(null) }
    var aboutOpen by remember { mutableStateOf(false) }
    var authFlow by remember(bridge) { mutableStateOf(SourceAuthFlowVm()) }

    LaunchedEffect(bridge, authFlow.busy, authFlow.sourceId) {
        if (!authFlow.busy) return@LaunchedEffect
        while (true) {
            delay(350L)
            val next = withContext(Dispatchers.Default) { bridge.pollSourceSignIn() }
            next.openUrl?.let { url -> bridge.openExternalUrl(url) }
            authFlow = next
            if (next.completed) {
                sources = withContext(Dispatchers.Default) { bridge.sourcesVm() }
                break
            }
            if (!next.busy) break
        }
    }

    // Load preferences state asynchronously so opening Preferences animates cleanly on Frame 1
    // without blocking the main thread on sequential FFI/JSON calls.
    LaunchedEffect(bridge, museumBridge, toolsBridge, rackBridge, milkdropBridge, milkdropRevision, route) {
        val loaded =
            withContext(Dispatchers.Default) {
                val mdSummary =
                    milkdropBridge?.state()?.let { st ->
                        val source =
                            when {
                                st.favoritesOn -> "Favorites (${st.favoriteCount})"
                                st.activePack != null -> "${st.activePack} (${st.presets.size})"
                                else -> "Built-in Idle"
                            }
                        "Milkdrop · $source"
                    } ?: "Milkdrop"
                PrefsSnapshot(
                    sources = bridge.sourcesVm(),
                    settings = bridge.settingsVm(),
                    installedSkins = museumBridge.installedSkins(),
                    crossfadeOn = toolsBridge?.crossfade() ?: false,
                    playerPrefs = toolsBridge?.playerPrefs() ?: PlayerPrefsVm(),
                    userPlugins = toolsBridge?.userPlugins().orEmpty(),
                    activeEffectsCount = rackBridge?.rackEffects()?.count { it.on } ?: 0,
                    milkdropSummary = mdSummary,
                )
            }
        sources = loaded.sources
        settings = loaded.settings
        installedSkins = loaded.installedSkins
        crossfadeOn = loaded.crossfadeOn
        playerPrefs = loaded.playerPrefs
        userPlugins = loaded.userPlugins
        activeEffectsCount = loaded.activeEffectsCount
        milkdropSummary = loaded.milkdropSummary
    }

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
            PrefsRoute.Root -> s.prefsTitle
            PrefsRoute.Skins -> s.prefsMobilePlayerAndSkins
            PrefsRoute.OnlineSkins -> s.museumTitle
            PrefsRoute.Effects -> s.prefsPageEffects
            PrefsRoute.Milkdrop -> s.milkdropTitle
            PrefsRoute.Plugins -> s.prefsMobilePlugins
            PrefsRoute.Sources -> s.prefsMobileAddSource
            PrefsRoute.Language -> s.langLabel
            is PrefsRoute.SourceDetail -> sources.added.firstOrNull { it.id == r.id }?.name ?: s.prefsSectionMusicSources
        }

    fun goBack() {
        val leavingDirect =
            (startPage == PrefsStartPage.ONLINE_SKINS && route == PrefsRoute.OnlineSkins) ||
                (startPage == PrefsStartPage.EFFECTS && route == PrefsRoute.Effects) ||
                (startPage == PrefsStartPage.MILKDROP && route == PrefsRoute.Milkdrop)
        if (leavingDirect || route == PrefsRoute.Root) {
            onClose()
            return
        }
        route =
            when (route) {
                PrefsRoute.Root -> PrefsRoute.Root
                PrefsRoute.Skins, PrefsRoute.Sources, PrefsRoute.Effects, PrefsRoute.Milkdrop, PrefsRoute.Language -> PrefsRoute.Root
                PrefsRoute.Plugins -> if (rackBridge != null) PrefsRoute.Effects else PrefsRoute.Root
                PrefsRoute.OnlineSkins -> PrefsRoute.Skins
                is PrefsRoute.SourceDetail -> PrefsRoute.Root
            }
    }

    val activeSkinLabel =
        when (currentSkin) {
            "modern" -> "Walkit Modern"
            "classic" -> "Walkit Classic"
            else -> installedSkins.firstOrNull { it.id == currentSkin }?.name ?: "Custom Skin"
        }

    Box(modifier = modifier.fillMaxSize()) {
        Column(modifier = Modifier.fillMaxSize().background(palette.window)) {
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
                    installedSkins = installedSkins,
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
                    onUninstallSkin =
                        toolsBridge?.let { tools ->
                            { md5 ->
                                tools.deleteInstalledSkin(md5)
                                installedSkins = museumBridge.installedSkins()
                                if (currentSkin == "installed:$md5") {
                                    onSelectSkin("classic")
                                }
                            }
                        },
                )
            } else if (active == PrefsRoute.Effects && rackBridge != null) {
                AlpacaRackScreen(
                    rackBridge = rackBridge,
                    bottomPadding = bottomPadding,
                    onManagePlugins = { route = PrefsRoute.Plugins },
                )
            } else if (active == PrefsRoute.Milkdrop && milkdropBridge != null) {
                DisposableEffect(Unit) {
                    onDispose { onMilkdropPreviewBoundsDp(null) }
                }
                AlpacaMilkdropScreen(
                    bridge = milkdropBridge,
                    topPadding = 0.dp,
                    bottomPadding = bottomPadding,
                    onClose = ::goBack,
                    showTopBar = false,
                    revision = milkdropRevision,
                    onOpenFullscreen = onOpenMilkdropFullscreen,
                    onPreviewBoundsDp = { x, y, w, h -> onMilkdropPreviewBoundsDp(VisBoundsDp(x, y, w, h)) },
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
                            // Matches Android PreferencesScreen.kt: Music Sources come first!
                            AlpacaPrefsSection(s.prefsSectionMusicSources)
                            AlpacaPrefsGroup {
                                if (onImportLocalMusic != null) {
                                    AlpacaPrefsNavRow(
                                        title = s.prefsMobileThisPhone,
                                        summary = "Import audio files or folders from Files",
                                        tag = "prefs.import.local_music",
                                        selected = false,
                                        onClick = onImportLocalMusic,
                                    )
                                }
                                sources.added.forEach { src ->
                                    val summary =
                                        when (val acct = src.account) {
                                            SourceAccountVm.NoAccount -> s.sourceSettings
                                            SourceAccountVm.SignedOut -> s.sourceSignIn
                                            is SourceAccountVm.SignedIn -> acct.name.ifBlank { s.sourceSignedIn }
                                        }
                                    AlpacaPrefsNavRow(
                                        title = src.name,
                                        summary = summary,
                                        tag = "prefs.source.${src.id}",
                                        selected = false,
                                        onClick = { route = PrefsRoute.SourceDetail(src.id) },
                                    )
                                }
                                if (sources.addable.isNotEmpty()) {
                                    AlpacaPrefsNavRow(
                                        title = s.prefsMobileAddSource,
                                        summary = sources.addable.joinToString(", ") { it.name },
                                        tag = "prefs.open.sources",
                                        selected = false,
                                        onClick = { route = PrefsRoute.Sources },
                                    )
                                }
                            }

                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsSection(s.prefsSectionSound)
                            AlpacaPrefsGroup {
                                if (rackBridge != null) {
                                    AlpacaPrefsNavRow(
                                        title = s.prefsPageEffects,
                                        summary =
                                            if (activeEffectsCount > 0) {
                                                "$activeEffectsCount active · effect chain & peak limiter"
                                            } else {
                                                "Effect chain, plug-ins and peak limiter"
                                            },
                                        tag = "prefs.open.effects",
                                        selected = false,
                                        onClick = { route = PrefsRoute.Effects },
                                    )
                                }
                                if (toolsBridge != null) {
                                    AlpacaPrefsSwitchRow(
                                        title = s.prefsMobileCrossfade,
                                        summary = "Smoothly blend between consecutive tracks",
                                        checked = crossfadeOn,
                                        tag = "prefs.crossfade",
                                        onChange = { on ->
                                            crossfadeOn = on
                                            toolsBridge.setCrossfade(on)
                                        },
                                    )
                                }
                                if (onImportLuaPlugin != null || toolsBridge != null) {
                                    AlpacaPrefsNavRow(
                                        title = s.prefsMobilePlugins,
                                        summary =
                                            if (userPlugins.isEmpty()) {
                                                "Plug-ins you added, and adding more"
                                            } else {
                                                "${userPlugins.size} custom plug-in(s) installed"
                                            },
                                        tag = "prefs.open.plugins",
                                        selected = false,
                                        onClick = { route = PrefsRoute.Plugins },
                                    )
                                }
                            }

                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsSection(s.prefsSectionLookAndFeel)
                            AlpacaPrefsGroup {
                                AlpacaPrefsNavRow(
                                    title = s.prefsMobilePlayerAndSkins,
                                    summary = activeSkinLabel,
                                    tag = "prefs.open.skins",
                                    selected = false,
                                    onClick = { route = PrefsRoute.Skins },
                                )
                                if (milkdropBridge != null) {
                                    AlpacaPrefsNavRow(
                                        title = s.prefsPageVisualizer,
                                        summary = milkdropSummary,
                                        tag = "prefs.open.milkdrop",
                                        selected = false,
                                        onClick = { route = PrefsRoute.Milkdrop },
                                    )
                                }
                                AlpacaPrefsSwitchRow(
                                    title = s.menuShuffle,
                                    summary = "Play tracks in random order",
                                    checked = settings.shuffle,
                                    tag = "prefs.shuffle",
                                    onChange = { on -> send(MobileAction.SetSetting("shuffle", on.toString())) },
                                )
                                val currentLangLabel =
                                    if (settings.locale.equals("system", ignoreCase = true) || settings.locale.isBlank()) {
                                        s.langSystem
                                    } else {
                                        AlpacaLocale.fromTag(settings.locale).nativeName
                                    }
                                AlpacaPrefsNavRow(
                                    title = s.langLabel,
                                    summary = currentLangLabel,
                                    tag = "prefs.open.language",
                                    selected = false,
                                    onClick = { route = PrefsRoute.Language },
                                )
                            }

                            Spacer(Modifier.height(12.dp))
                            AlpacaPrefsGroup {
                                AlpacaPrefsNavRow(
                                    title = s.menuAboutAlpaca,
                                    summary = "Version, license & shared Rust engine",
                                    tag = "prefs.open.about",
                                    selected = false,
                                    onClick = { aboutOpen = true },
                                )
                            }
                        }

                        PrefsRoute.Language -> {
                            AlpacaPrefsSection(s.langLabel)
                            AlpacaPrefsGroup {
                                val pref = settings.locale.ifBlank { "system" }
                                AlpacaPrefsRadioRow(
                                    title = s.langSystem,
                                    summary = AlpacaLocale.fromTag(systemLocaleTag()).nativeName,
                                    selected = pref.equals("system", ignoreCase = true),
                                    tag = "prefs.locale.system",
                                    onSelect = {
                                        send(MobileAction.SetSetting("locale", "system"))
                                        onLocaleChanged?.invoke("system")
                                    },
                                )
                                AlpacaLocale.entries.forEach { loc ->
                                    AlpacaPrefsRadioRow(
                                        title = loc.nativeName,
                                        summary = loc.code,
                                        selected = !pref.equals("system", ignoreCase = true) && AlpacaLocale.fromTag(pref) == loc,
                                        tag = "prefs.locale.${loc.code}",
                                        onSelect = {
                                            send(MobileAction.SetSetting("locale", loc.code))
                                            onLocaleChanged?.invoke(loc.code)
                                        },
                                    )
                                }
                            }
                        }

                        PrefsRoute.Skins -> {
                            AlpacaPrefsSection("Online Museum")
                            AlpacaPrefsGroup {
                                AlpacaPrefsNavRow(
                                    title = "Get more skins…",
                                    summary = "Browse 100,000+ skins in the Winamp Skin Museum",
                                    tag = "prefs.open.online_skins",
                                    selected = false,
                                    onClick = { route = PrefsRoute.OnlineSkins },
                                )
                                if (onImportSkinFile != null) {
                                    AlpacaPrefsNavRow(
                                        title = "Load skin…",
                                        summary = "Import a .wsz or .wal archive from Files",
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

                            if (toolsBridge != null) {
                                Spacer(Modifier.height(14.dp))
                                AlpacaPrefsSection("Lists & Touch")
                                AlpacaCard {
                                    Column(
                                        modifier = Modifier.fillMaxWidth().padding(16.dp),
                                        verticalArrangement = Arrangement.spacedBy(12.dp),
                                    ) {
                                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                            Text(
                                                text = "List font",
                                                color = palette.text,
                                                fontSize = AlpacaTokens.Type.rowTitle,
                                                fontWeight = FontWeight.Medium,
                                            )
                                            AlpacaSegmentedControl(
                                                options = listOf("Skin" to 1f, "Regular" to 0f),
                                                selectedValue = if (playerPrefs.skinListFont) 1f else 0f,
                                                enabled = true,
                                                tagPrefix = "prefs.lists.font",
                                                onSelect = { chosen ->
                                                    val next = playerPrefs.copy(skinListFont = chosen >= 0.5f)
                                                    playerPrefs = next
                                                    toolsBridge.setPlayerPrefs(next)
                                                },
                                            )
                                            Text(
                                                text =
                                                    if (playerPrefs.skinListFont) {
                                                        "The skin's pixel letters, like the song title in the main window."
                                                    } else {
                                                        "A regular font, drawn smooth, with small and capital letters."
                                                    },
                                                color = palette.dim,
                                                fontSize = AlpacaTokens.Type.caption,
                                                lineHeight = 17.sp,
                                            )
                                        }

                                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                            Text(
                                                text = "Row height",
                                                color = palette.text,
                                                fontSize = AlpacaTokens.Type.rowTitle,
                                                fontWeight = FontWeight.Medium,
                                            )
                                            val rowIndex =
                                                when (playerPrefs.rowHeight) {
                                                    "classic" -> 0f
                                                    "large" -> 2f
                                                    else -> 1f
                                                }
                                            AlpacaSegmentedControl(
                                                options = listOf("Classic" to 0f, "Roomy" to 1f, "Large" to 2f),
                                                selectedValue = rowIndex,
                                                enabled = true,
                                                tagPrefix = "prefs.lists.rows",
                                                onSelect = { chosen ->
                                                    val key =
                                                        when (chosen.toInt()) {
                                                            0 -> "classic"
                                                            2 -> "large"
                                                            else -> "roomy"
                                                        }
                                                    val next = playerPrefs.copy(rowHeight = key)
                                                    playerPrefs = next
                                                    toolsBridge.setPlayerPrefs(next)
                                                },
                                            )
                                            Text(
                                                text =
                                                    if (playerPrefs.rowHeight == "classic") {
                                                        "Rows as tight as Winamp's. Pick a taller one if they are hard to tap."
                                                    } else {
                                                        "Taller rows in the playlist with more room for a finger."
                                                    },
                                                color = palette.dim,
                                                fontSize = AlpacaTokens.Type.caption,
                                                lineHeight = 17.sp,
                                            )
                                        }
                                    }
                                }
                                Spacer(Modifier.height(10.dp))
                                AlpacaPrefsGroup {
                                    AlpacaPrefsSwitchRow(
                                        title = "Tap assist",
                                        summary = "Wider touch targets around small skin buttons",
                                        checked = playerPrefs.tapAssist,
                                        tag = "prefs.tap_assist",
                                        onChange = { on ->
                                            val next = playerPrefs.copy(tapAssist = on)
                                            playerPrefs = next
                                            toolsBridge.setPlayerPrefs(next)
                                        },
                                    )
                                }
                            }
                        }

                        PrefsRoute.Plugins -> {
                            Spacer(Modifier.height(12.dp))
                            Text(
                                text = "Add Lua DSP effect plug-ins (.lua) to extend the Effects rack.",
                                color = palette.dim,
                                fontSize = AlpacaTokens.Type.rowSubtitle,
                                lineHeight = 19.sp,
                            )
                            Spacer(Modifier.height(14.dp))
                            if (onImportLuaPlugin != null) {
                                AlpacaPrimaryButton(
                                    text = "Add plug-in (.lua)",
                                    onClick = onImportLuaPlugin,
                                )
                            }
                            if (userPlugins.isEmpty()) {
                                Spacer(Modifier.height(28.dp))
                                Text(
                                    text = "No custom plug-ins added yet",
                                    color = palette.text,
                                    fontSize = AlpacaTokens.Type.rowTitle,
                                    fontWeight = FontWeight.Medium,
                                )
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    text = "Built-in effects are always available in the Effects rack.",
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.rowSubtitle,
                                )
                            } else {
                                Spacer(Modifier.height(14.dp))
                                userPlugins.forEach { plugin ->
                                    AlpacaCard {
                                        Row(
                                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                                        ) {
                                            Column(modifier = Modifier.weight(1f)) {
                                                Text(
                                                    text = plugin.name,
                                                    color = palette.text,
                                                    fontSize = AlpacaTokens.Type.rowTitle,
                                                    fontWeight = FontWeight.SemiBold,
                                                )
                                                val meta =
                                                    listOf(plugin.version, plugin.author)
                                                        .filter { it.isNotBlank() }
                                                        .joinToString(" · ")
                                                if (meta.isNotEmpty()) {
                                                    Text(
                                                        text = meta,
                                                        color = palette.dim,
                                                        fontSize = AlpacaTokens.Type.caption,
                                                    )
                                                }
                                                if (plugin.about.isNotBlank()) {
                                                    Spacer(Modifier.height(2.dp))
                                                    Text(
                                                        text = plugin.about,
                                                        color = palette.dim,
                                                        fontSize = AlpacaTokens.Type.caption,
                                                    )
                                                }
                                            }
                                            AlpacaSecondaryButton(
                                                text = "Remove",
                                                onClick = { confirmingRemovePlugin = plugin },
                                            )
                                        }
                                    }
                                    Spacer(Modifier.height(10.dp))
                                }
                                Text(
                                    text = "Built-in effects are always available in the Effects rack.",
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.caption,
                                )
                            }
                        }

                        PrefsRoute.Sources -> {
                            AlpacaPrefsSection("Available Music Sources")
                            if (sources.addable.isEmpty()) {
                                Text(
                                    text = "All built-in music sources are already added.",
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.rowSubtitle,
                                    modifier = Modifier.padding(vertical = 8.dp),
                                )
                            } else {
                                AlpacaPrefsGroup {
                                    sources.addable.forEach { item ->
                                        AlpacaPrefsNavRow(
                                            title = item.name,
                                            summary = "Tap to configure",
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
                                val matchingFlow = authFlow.takeIf { it.sourceId == src.id }
                                BuiltinSourceSettingsContent(
                                    account = src.account,
                                    fields = src.signInFields,
                                    settings = src.settings,
                                    busy = matchingFlow?.busy == true,
                                    statusNote = matchingFlow?.statusNote,
                                    error = matchingFlow?.error,
                                    onFormSignIn = { pairs ->
                                        send(
                                            MobileAction.SignInForm(
                                                id = src.id,
                                                fields = pairs.map { (k, v) -> listOf(k, v) },
                                            ),
                                        )
                                    },
                                    onFlowSignInStart = {
                                        authFlow = SourceAuthFlowVm(sourceId = src.id, busy = true)
                                        scope.launch {
                                            withContext(Dispatchers.Default) {
                                                bridge.startSourceSignIn(src.id)
                                            }
                                        }
                                    },
                                    onFlowSignInCancel = {
                                        scope.launch {
                                            withContext(Dispatchers.Default) {
                                                bridge.cancelSourceSignIn()
                                            }
                                            authFlow = SourceAuthFlowVm()
                                        }
                                    },
                                    onSignOut = {
                                        authFlow = SourceAuthFlowVm()
                                        send(MobileAction.SignOut(src.id))
                                    },
                                    onSetSetting = { key, value -> send(MobileAction.SetSourceSetting(src.id, key, value)) },
                                    onRemove = {
                                        authFlow = SourceAuthFlowVm()
                                        send(MobileAction.RemoveSource(src.id))
                                        route = PrefsRoute.Root
                                    },
                                )
                            }
                        }

                        PrefsRoute.OnlineSkins, PrefsRoute.Effects, PrefsRoute.Milkdrop -> Unit
                    }
                }
            }
        }
    }

    confirmingRemovePlugin?.let { plugin ->
        Dialog(onDismissRequest = { confirmingRemovePlugin = null }) {
            AlpacaAlertCard(
                title = "Remove ${plugin.name}?",
                confirmLabel = "Remove",
                onConfirm = {
                    toolsBridge?.removeUserPlugin(plugin.id)
                    userPlugins = toolsBridge?.userPlugins().orEmpty()
                    confirmingRemovePlugin = null
                },
                dismissLabel = "Cancel",
                onDismiss = { confirmingRemovePlugin = null },
            ) {
                Text(
                    text = "This removes the plug-in file and takes it out of the Effects rack.",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                )
                }
            }
        }

        AlpacaAboutOverlay(
            visible = aboutOpen,
            onDismiss = { aboutOpen = false },
        )
    }
}
