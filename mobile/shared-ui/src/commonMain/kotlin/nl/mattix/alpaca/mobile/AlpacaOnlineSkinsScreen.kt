// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** One classic skin returned by the Winamp Skin Museum via `core/mobile`. */
@Serializable
data class MuseumSkinVm(
    val md5: String,
    val filename: String,
    @SerialName("screenshot_url") val screenshotUrl: String = "",
    @SerialName("download_url") val downloadUrl: String = "",
    @SerialName("museum_url") val museumUrl: String? = null,
    @SerialName("readme_text") val readmeText: String? = null,
    val nsfw: Boolean = false,
)

/** One paged response from the Winamp Skin Museum via `core/mobile`. */
@Serializable
data class MuseumPageVm(
    val total: Int = 0,
    val offset: Int = 0,
    val more: Boolean = false,
    val items: List<MuseumSkinVm> = emptyList(),
)

/** One locally installed museum skin stored under `<data_dir>/skins/`. */
@Serializable
data class InstalledSkinVm(
    val id: String,
    val md5: String,
    val name: String,
    val filename: String,
)

/** Platform-neutral bridge to the Rust Winamp Skin Museum client in `core/mobile`. */
interface SkinMuseumBridge {
    fun activeSkinId(): String

    fun installedSkins(): List<InstalledSkinVm>

    fun museumPage(
        query: String?,
        offset: Int,
        count: Int,
        shuffleSeed: Int? = null,
    ): MuseumPageVm

    fun museumThumbnail(
        md5: String,
        url: String,
    ): ByteArray?

    fun installMuseumSkin(
        md5: String,
        filename: String,
        downloadUrl: String,
    ): InstalledSkinVm
}

private enum class MuseumOrder {
    MUSEUM,
    SHUFFLED,
}

private const val PAGE_SIZE = 30

/**
 * Shared 120 Hz Winamp Skin Museum browser in `commonMain`, backed by Rust (`core/mobile`).
 * Matches Android's `OnlineSkinsScreen` + `SkinFilters` + `SkinViewer` (Museum / Shuffled /
 * Installed filter chips, search, infinite paging, crisp screenshot + author readme viewer,
 * Install / Use / Uninstall). Runs identically on iOS (Metal) and Android (Vulkan).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AlpacaOnlineSkinsScreen(
    museumBridge: SkinMuseumBridge,
    installedSkins: List<InstalledSkinVm>,
    bottomPadding: Dp,
    onSkinInstalled: (InstalledSkinVm) -> Unit,
    onSelectInstalled: (String) -> Unit,
    modifier: Modifier = Modifier,
    onUninstallSkin: ((md5: String) -> Unit)? = null,
) {
    val palette = LocalAlpacaPalette.current
    val scope = rememberCoroutineScope()
    val installedIds = remember(installedSkins) { installedSkins.mapTo(HashSet()) { it.id } }

    var queryText by remember { mutableStateOf("") }
    var activeQuery by remember { mutableStateOf<String?>(null) }
    var order by remember { mutableStateOf(MuseumOrder.MUSEUM) }
    var shuffleSeed by remember { mutableIntStateOf(1) }
    var onlyInstalled by remember { mutableStateOf(false) }

    var items by remember { mutableStateOf<List<MuseumSkinVm>>(emptyList()) }
    var total by remember { mutableStateOf(0) }
    var hasMore by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(true) }
    var loadingMore by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var selected by remember { mutableStateOf<MuseumSkinVm?>(null) }
    var installing by remember { mutableStateOf(false) }
    var installError by remember { mutableStateOf<String?>(null) }
    // Non-snapshot cache so inserting one decoded thumbnail only recomposes that single card
    // instead of invalidating every visible grid item during fast scrolling.
    val thumbCache = remember { LinkedHashMap<String, ImageBitmap>() }

    LaunchedEffect(queryText) {
        delay(280)
        activeQuery = queryText.trim().takeIf { it.isNotEmpty() }
    }

    LaunchedEffect(activeQuery, order, shuffleSeed, onlyInstalled, installedSkins) {
        if (onlyInstalled) {
            loading = false
            error = null
            hasMore = false
            val q = activeQuery?.lowercase()
            val local =
                installedSkins
                    .filter { q == null || it.name.lowercase().contains(q) || it.filename.lowercase().contains(q) }
                    .map {
                        MuseumSkinVm(
                            md5 = it.md5,
                            filename = it.filename,
                            screenshotUrl = "https://r2.webampskins.org/screenshots/${it.md5}.png",
                            downloadUrl = "https://r2.webampskins.org/skins/${it.md5}.wsz",
                        )
                    }
            items = local
            total = local.size
            return@LaunchedEffect
        }

        loading = true
        error = null
        items = emptyList()
        hasMore = false
        val q = activeQuery
        val seed = if (q == null && order == MuseumOrder.SHUFFLED) shuffleSeed else null
        val res =
            runCatching {
                withContext(Dispatchers.Default) {
                    museumBridge.museumPage(q, 0, PAGE_SIZE, seed)
                }
            }
        res.onSuccess { page ->
            items = page.items
            total = page.total
            hasMore = page.more
        }.onFailure { err ->
            error = err.message ?: "Could not reach Winamp Skin Museum"
        }
        loading = false
    }

    fun loadNextPage() {
        if (onlyInstalled || loading || loadingMore || !hasMore) return
        loadingMore = true
        val offset = items.size
        val q = activeQuery
        val seed = if (q == null && order == MuseumOrder.SHUFFLED) shuffleSeed else null
        scope.launch {
            val res =
                runCatching {
                    withContext(Dispatchers.Default) {
                        museumBridge.museumPage(q, offset, PAGE_SIZE, seed)
                    }
                }
            res.onSuccess { page ->
                val seen = items.mapTo(HashSet()) { it.md5 }
                items = items + page.items.filter { seen.add(it.md5) }
                total = page.total
                hasMore = page.more
            }
            loadingMore = false
        }
    }

    val activeDetail = selected
    if (activeDetail != null) {
        val installedId = "installed:${activeDetail.md5.lowercase()}"
        val isInstalled = installedIds.contains(installedId)
        var preview by remember(activeDetail.md5) { mutableStateOf(thumbCache[activeDetail.md5]) }

        LaunchedEffect(activeDetail.md5) {
            if (preview == null && activeDetail.screenshotUrl.isNotEmpty()) {
                val bmp =
                    withContext(Dispatchers.Default) {
                        museumBridge.museumThumbnail(activeDetail.md5, activeDetail.screenshotUrl)
                            ?.let { decodeImageBitmap(it) }
                    }
                if (bmp != null) {
                    thumbCache[activeDetail.md5] = bmp
                    preview = bmp
                }
            }
        }

        Column(
            modifier =
                modifier
                    .fillMaxSize()
                    .background(palette.window)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp, vertical = 12.dp)
                    .padding(bottom = bottomPadding + 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AlpacaSecondaryButton(
                    text = "Back to Museum",
                    onClick = {
                        if (!installing) {
                            selected = null
                            installError = null
                        }
                    },
                )
                if (isInstalled) {
                    Text(
                        text = "Installed",
                        color = palette.accent,
                        fontSize = AlpacaTokens.Type.caption,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }

            Box(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .aspectRatio(275f / 348f)
                        .clip(RoundedCornerShape(AlpacaTokens.Radius.card))
                        .background(palette.card)
                        .border(1.dp, palette.edge, RoundedCornerShape(AlpacaTokens.Radius.card)),
                contentAlignment = Alignment.Center,
            ) {
                val previewBmp = preview
                if (previewBmp != null) {
                    Image(
                        bitmap = previewBmp,
                        contentDescription = activeDetail.filename,
                        contentScale = ContentScale.Fit,
                        filterQuality = FilterQuality.None,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Text(
                        text = "Loading preview...",
                        color = palette.dim,
                        fontSize = AlpacaTokens.Type.caption,
                    )
                }
            }

            Text(
                text = prettySkinName(activeDetail.filename),
                color = palette.text,
                fontSize = AlpacaTokens.Type.subTitle,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = activeDetail.filename,
                color = palette.dim,
                fontSize = AlpacaTokens.Type.caption,
            )

            if (installError != null) {
                Text(
                    text = installError.orEmpty(),
                    color = palette.accent,
                    fontSize = AlpacaTokens.Type.caption,
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                AlpacaPrimaryButton(
                    text =
                        when {
                            installing -> "Downloading..."
                            isInstalled -> "Use Skin"
                            else -> "Install & Use"
                        },
                    enabled = !installing,
                    modifier = Modifier.weight(1f),
                    onClick = {
                        if (isInstalled) {
                            onSelectInstalled(installedId)
                            selected = null
                        } else {
                            installing = true
                            installError = null
                            scope.launch {
                                val res =
                                    runCatching {
                                        withContext(Dispatchers.Default) {
                                            museumBridge.installMuseumSkin(
                                                md5 = activeDetail.md5,
                                                filename = activeDetail.filename,
                                                downloadUrl = activeDetail.downloadUrl,
                                            )
                                        }
                                    }
                                installing = false
                                res.onSuccess { installed ->
                                    selected = null
                                    onSkinInstalled(installed)
                                }.onFailure { err ->
                                    installError = err.message ?: "Failed to install skin"
                                }
                            }
                        }
                    },
                )
                if (isInstalled && onUninstallSkin != null) {
                    AlpacaSecondaryButton(
                        text = "Uninstall",
                        enabled = !installing,
                        onClick = {
                            onUninstallSkin(activeDetail.md5)
                            selected = null
                        },
                    )
                }
            }

            val readme = activeDetail.readmeText?.trim()
            if (!readme.isNullOrEmpty()) {
                AlpacaCard {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = "Readme",
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.caption,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = readme,
                            color = palette.text,
                            fontSize = 12.sp,
                            fontFamily = FontFamily.Monospace,
                            lineHeight = 16.sp,
                        )
                    }
                }
            }
        }
        return
    }

    Column(modifier = modifier.fillMaxSize().background(palette.window)) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AlpacaTextField(
                value = queryText,
                onValueChange = { queryText = it },
                label = "",
                placeholder = "Search Winamp Skin Museum...",
                modifier = Modifier.fillMaxWidth(),
            )
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                AlpacaChip(
                    label = "Museum",
                    selected = !onlyInstalled && order == MuseumOrder.MUSEUM,
                    enabled = activeQuery == null,
                    onClick = {
                        onlyInstalled = false
                        order = MuseumOrder.MUSEUM
                    },
                )
                AlpacaChip(
                    label = "Shuffled",
                    selected = !onlyInstalled && order == MuseumOrder.SHUFFLED,
                    enabled = activeQuery == null,
                    onClick = {
                        onlyInstalled = false
                        order = MuseumOrder.SHUFFLED
                        shuffleSeed = (shuffleSeed * 1103515245 + 12345) and 0x7fffffff
                    },
                )
                AlpacaChip(
                    label = "Installed (${installedSkins.size})",
                    selected = onlyInstalled,
                    onClick = { onlyInstalled = !onlyInstalled },
                )
            }
            val status =
                when {
                    onlyInstalled -> "${items.size} installed skins"
                    loading -> "Loading Winamp Skin Museum..."
                    error != null -> error.orEmpty()
                    activeQuery != null -> "${items.size} matching skins"
                    total > 0 && order == MuseumOrder.SHUFFLED -> "Shuffled · $total classic skins"
                    total > 0 -> "$total classic skins"
                    else -> "No skins found"
                }
            Text(
                text = status,
                color = if (error != null) palette.accent else palette.dim,
                fontSize = AlpacaTokens.Type.caption,
            )
        }

        LazyVerticalGrid(
            columns = GridCells.Fixed(2),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = bottomPadding + 28.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) {
            itemsIndexed(items, key = { _, skin -> skin.md5 }) { index, skin ->
                if (index >= items.size - 6) {
                    LaunchedEffect(items.size) { loadNextPage() }
                }
                var thumb by remember(skin.md5) { mutableStateOf(thumbCache[skin.md5]) }
                LaunchedEffect(skin.md5) {
                    if (thumb == null && skin.screenshotUrl.isNotEmpty()) {
                        val bmp =
                            withContext(Dispatchers.Default) {
                                museumBridge.museumThumbnail(skin.md5, skin.screenshotUrl)
                                    ?.let { decodeImageBitmap(it) }
                            }
                        if (bmp != null) {
                            if (thumbCache.size >= 160) {
                                thumbCache.keys.firstOrNull()?.let { thumbCache.remove(it) }
                            }
                            thumbCache[skin.md5] = bmp
                            thumb = bmp
                        }
                    }
                }
                val isInstalled = installedIds.contains("installed:${skin.md5.lowercase()}")
                AlpacaCard(
                    highlighted = isInstalled,
                    onClick = {
                        installError = null
                        selected = skin
                    },
                ) {
                    Box(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .aspectRatio(275f / 348f)
                                .background(palette.window),
                        contentAlignment = Alignment.Center,
                    ) {
                        val thumbBmp = thumb
                        if (thumbBmp != null) {
                            Image(
                                bitmap = thumbBmp,
                                contentDescription = skin.filename,
                                contentScale = ContentScale.Crop,
                                filterQuality = FilterQuality.None,
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = prettySkinName(skin.filename),
                            color = palette.text,
                            fontSize = AlpacaTokens.Type.caption,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        if (isInstalled) {
                            Spacer(Modifier.size(4.dp))
                            Text(
                                text = "✓",
                                color = palette.accent,
                                fontSize = AlpacaTokens.Type.caption,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }
                }
            }

            if (loadingMore) {
                item(span = { GridItemSpan(2) }) {
                    Box(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "Loading more skins...",
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.caption,
                        )
                    }
                }
            }
        }
    }
}

private fun prettySkinName(filename: String): String =
    filename
        .removeSuffix(".wsz")
        .removeSuffix(".WSZ")
        .removeSuffix(".wal")
        .removeSuffix(".WAL")
        .replace('_', ' ')
        .trim()
        .ifEmpty { filename }
