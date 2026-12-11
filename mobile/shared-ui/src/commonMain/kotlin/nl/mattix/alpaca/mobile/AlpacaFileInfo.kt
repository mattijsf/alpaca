// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private enum class MobileInfoTab {
    Tags,
    Artwork,
    Lyrics,
    Technical,
}

/**
 * Rich, compact, adaptive File Info Viewer & Editor shared across Android and iOS.
 *
 * Adapts to whatever information is actually present (hiding empty Artwork/Lyrics tabs in View
 * mode, omitting blank tags, collapsing raw frames), while unlocking full inline tag editing,
 * "+ Add field", Guess from Filename, multi-slot Artwork gallery (Front, Back, Disc, Leaflet,
 * Backdrop, Folder art) with full-screen zoom, synced/plain Lyrics viewing & editing, and
 * source ratings/favorites when supported.
 */
@Composable
fun AlpacaFileInfoDialog(
    location: String,
    fallback: FileInfoVm? = null,
    actions: FileInfoActions? = null,
    reloadKey: Int = 0,
    autoEnterEditKey: Int = 0,
    accessNotice: String? = null,
    accessActionLabel: String? = null,
    onRequestReadAccess: (() -> Unit)? = null,
    onRequestWriteAccess: (() -> Unit)? = null,
    onPickArtwork: ((onPicked: (mime: String, bytes: ByteArray) -> Unit) -> Unit)? = null,
    onSaveArtwork: ((suggestedName: String, mime: String, bytes: ByteArray) -> Unit)? = null,
    onShareArtwork: ((suggestedName: String, mime: String, bytes: ByteArray) -> Unit)? = null,
    onSaved: ((FileInfoVm) -> Unit)? = null,
    onDismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var info by remember(location) { mutableStateOf(fallback) }
    var loading by remember(location) { mutableStateOf(actions != null && location.isNotBlank()) }
    var activeTab by remember(location) { mutableStateOf(MobileInfoTab.Tags) }
    var editing by remember(location) { mutableStateOf(false) }
    var saving by remember(location) { mutableStateOf(false) }
    var statusMessage by remember(location) { mutableStateOf<Pair<String, Boolean>?>(null) }

    LaunchedEffect(fallback) {
        if (actions == null && fallback != null) {
            info = fallback
        }
    }

    // Decoded artwork bitmap cache keyed by artId
    val artBitmaps = remember(location) { mutableStateMapOf<String, ImageBitmap>() }
    var selectedArtIndex by remember(location) { mutableIntStateOf(0) }
    var zoomedBitmap by remember { mutableStateOf<ImageBitmap?>(null) }
    var rolePickerIndex by remember { mutableStateOf<Int?>(null) }

    // Draft state for Edit mode
    val fieldDrafts = remember(location) { mutableStateMapOf<String, String>() }
    var visibleEditKeys by remember(location) { mutableStateOf<List<String>>(emptyList()) }
    var lyricsDraft by remember(location) { mutableStateOf("") }
    var showTimestamps by remember { mutableStateOf(true) }
    var rawExpanded by remember(location) { mutableStateOf(false) }

    // Load full rich FileInfo off the UI thread
    LaunchedEffect(location, actions, reloadKey) {
        if (actions == null || location.isBlank()) {
            loading = false
            return@LaunchedEffect
        }
        loading = true
        val loaded =
            withContext(Dispatchers.Default) {
                runCatching { actions.inspect(location) }.getOrNull()
            }
        if (loaded != null) {
            info = loaded
            // Preload primary artwork for the hero header
            val firstArt = loaded.artworks.firstOrNull()
            if (firstArt != null && !artBitmaps.containsKey(firstArt.id)) {
                val bytes =
                    withContext(Dispatchers.Default) {
                        runCatching { actions.artworkBytes(location, firstArt.id) }.getOrNull()
                    }
                bytes?.let { decodeImageBitmap(it) }?.let { artBitmaps[firstArt.id] = it }
            }
        }
        loading = false
    }

    // Lazy-load selected artwork when switching slots or opening Artwork tab
    val currentInfo = info
    LaunchedEffect(activeTab, selectedArtIndex, currentInfo?.artworks?.size) {
        if (actions == null || currentInfo == null) return@LaunchedEffect
        if (activeTab == MobileInfoTab.Artwork) {
            currentInfo.artworks.forEach { slot ->
                if (!artBitmaps.containsKey(slot.id)) {
                    val bytes =
                        withContext(Dispatchers.Default) {
                            runCatching { actions.artworkBytes(location, slot.id) }.getOrNull()
                        }
                    bytes?.let { decodeImageBitmap(it) }?.let { artBitmaps[slot.id] = it }
                }
            }
        }
    }

    fun startEditing(doc: FileInfoVm) {
        fieldDrafts.clear()
        val keys = mutableListOf<String>()
        CoreTagFields.forEach { (k, _, _) ->
            fieldDrafts[k] = doc.tag(k)
            keys.add(k)
        }
        ExtendedTagFields.forEach { (k, _) ->
            val v = doc.tag(k)
            if (v.isNotEmpty()) {
                fieldDrafts[k] = v
                keys.add(k)
            }
        }
        visibleEditKeys = keys
        lyricsDraft = doc.lyrics?.editableText() ?: ""
        editing = true
        statusMessage = null
    }

    var consumedAutoEditKey by remember(location) { mutableIntStateOf(0) }
    LaunchedEffect(autoEnterEditKey, info) {
        val current = info
        if (
            autoEnterEditKey > consumedAutoEditKey &&
            !editing &&
            current != null &&
            current.capabilities.canEditAnything
        ) {
            consumedAutoEditKey = autoEnterEditKey
            startEditing(current)
        }
    }

    fun applySave(doc: FileInfoVm) {
        if (actions == null || saving) return
        val changedFields = mutableMapOf<String, String?>()
        visibleEditKeys.forEach { k ->
            val now = fieldDrafts[k]?.trim() ?: ""
            val orig = doc.tag(k).trim()
            if (now != orig) {
                changedFields[k] = now.ifEmpty { null }
            }
        }
        val origLyrics = (doc.lyrics?.editableText() ?: "").trim()
        val nowLyrics = lyricsDraft.trim()
        val lyricsChanged = doc.capabilities.canEditLyrics && nowLyrics != origLyrics
        if (changedFields.isEmpty() && !lyricsChanged) {
            editing = false
            return
        }
        saving = true
        val payload =
            FileInfoEditPayload(
                fields = changedFields,
                lyricsChanged = lyricsChanged,
                lyricsText = nowLyrics.ifEmpty { null },
            ).toJsonString()
        scope.launch {
            val result =
                withContext(Dispatchers.Default) {
                    actions.saveEdit(location, payload)
                }
            saving = false
            result.fold(
                onSuccess = { refreshed ->
                    info = refreshed
                    editing = false
                    statusMessage = "Saved changes" to false
                    onSaved?.invoke(refreshed)
                },
                onFailure = { err ->
                    statusMessage = (err.message ?: "Could not save changes") to true
                },
            )
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        val palette = LocalAlpacaPalette.current
        val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
        val doc = currentInfo ?: FileInfoVm(location = location, displayName = "Track Info")

        val visibleTabs =
            remember(doc, editing) {
                buildList {
                    add(MobileInfoTab.Tags)
                    if (doc.artworks.isNotEmpty() || (editing && doc.capabilities.canEditArtwork)) {
                        add(MobileInfoTab.Artwork)
                    }
                    if (doc.lyrics?.isEmpty == false || (editing && doc.capabilities.canEditLyrics)) {
                        add(MobileInfoTab.Lyrics)
                    }
                    add(MobileInfoTab.Technical)
                }
            }
        if (activeTab !in visibleTabs) {
            activeTab = MobileInfoTab.Tags
        }

        Column(
            modifier =
                Modifier
                    .fillMaxWidth(0.94f)
                    .widthIn(min = 300.dp, max = 520.dp)
                    .heightIn(max = 680.dp)
                    .shadow(elevation = 16.dp, shape = shape)
                    .clip(shape)
                    .background(palette.window)
                    .border(1.dp, palette.edge, shape)
                    .testTag("info.heading"),
        ) {
            // Compact Hero Header
            HeroHeader(
                doc = doc,
                loading = loading,
                heroBitmap = doc.artworks.firstOrNull()?.let { artBitmaps[it.id] },
                onArtClick = {
                    if (MobileInfoTab.Artwork in visibleTabs) {
                        activeTab = MobileInfoTab.Artwork
                    }
                },
                onClose = onDismiss,
            )

            HorizontalDivider(color = palette.edge)

            // Adaptive Segmented Tab Bar + Edit/Save Controls
            TabAndActionBar(
                tabs = visibleTabs,
                activeTab = activeTab,
                artCount = doc.artworks.size,
                editing = editing,
                saving = saving,
                canEdit =
                    accessNotice == null &&
                        (doc.capabilities.canEditAnything || onRequestWriteAccess != null) &&
                        actions != null,
                onSelectTab = { activeTab = it },
                onStartEdit = {
                    if (doc.capabilities.canEditAnything) {
                        startEditing(doc)
                    } else {
                        onRequestWriteAccess?.invoke()
                    }
                },
                onCancelEdit = { editing = false },
                onSave = { applySave(doc) },
            )

            HorizontalDivider(color = palette.edge)

            // Scrollable Tab Content
            Column(
                modifier =
                    Modifier
                        .weight(1f, fill = false)
                        .verticalScroll(rememberScrollState())
                        .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (!loading && accessNotice != null) {
                    AccessNoticeCard(
                        message = accessNotice,
                        actionLabel = accessActionLabel,
                        onAction = onRequestReadAccess,
                    )
                }
                when (activeTab) {
                    MobileInfoTab.Tags ->
                        if (editing) {
                            TagsEditContent(
                                doc = doc,
                                visibleKeys = visibleEditKeys,
                                drafts = fieldDrafts,
                                canGuess = doc.source.kind == "local_file" && actions != null,
                                onAddKey = { key ->
                                    if (key !in visibleEditKeys) {
                                        visibleEditKeys = visibleEditKeys + key
                                        if (key !in fieldDrafts) {
                                            fieldDrafts[key] = ""
                                        }
                                    }
                                },
                                onGuessFilename = {
                                    scope.launch {
                                        val guessed =
                                            withContext(Dispatchers.Default) {
                                                actions?.guessFilenameTags(location) ?: emptyMap()
                                            }
                                        var filled = 0
                                        guessed.forEach { (k, v) ->
                                            if (fieldDrafts[k].isNullOrBlank() && v.isNotBlank()) {
                                                fieldDrafts[k] = v
                                                if (k !in visibleEditKeys) {
                                                    visibleEditKeys = visibleEditKeys + k
                                                }
                                                filled++
                                            }
                                        }
                                        statusMessage =
                                            if (filled > 0) {
                                                "Filled $filled field(s) from filename" to false
                                            } else {
                                                "Matching fields already filled" to false
                                            }
                                    }
                                },
                            )
                        } else {
                            TagsViewContent(
                                doc = doc,
                                onCopied = { statusMessage = "Copied to clipboard" to false },
                                onRate = { rating ->
                                    if (actions != null && doc.capabilities.canRate) {
                                        val payload = FileInfoEditPayload(rating = rating).toJsonString()
                                        scope.launch {
                                            withContext(Dispatchers.Default) {
                                                actions.saveEdit(location, payload)
                                            }.onSuccess { info = it }
                                        }
                                    }
                                },
                                onToggleFavorite = { fav ->
                                    if (actions != null && doc.capabilities.canFavorite) {
                                        val payload = FileInfoEditPayload(favorite = fav).toJsonString()
                                        scope.launch {
                                            withContext(Dispatchers.Default) {
                                                actions.saveEdit(location, payload)
                                            }.onSuccess { info = it }
                                        }
                                    }
                                },
                                onGuessStart =
                                    if (doc.source.kind == "local_file" && doc.capabilities.canEditAnything && actions != null) {
                                        {
                                            startEditing(doc)
                                            scope.launch {
                                                val guessed =
                                                    withContext(Dispatchers.Default) {
                                                        actions.guessFilenameTags(location)
                                                    }
                                                guessed.forEach { (k, v) ->
                                                    if (fieldDrafts[k].isNullOrBlank()) {
                                                        fieldDrafts[k] = v
                                                    }
                                                }
                                            }
                                        }
                                    } else {
                                        null
                                    },
                            )
                        }

                    MobileInfoTab.Artwork ->
                        ArtworkTabContent(
                            doc = doc,
                            bitmaps = artBitmaps,
                            selectedIndex = selectedArtIndex.coerceIn(0, (doc.artworks.size - 1).coerceAtLeast(0)),
                            onSelectIndex = { selectedArtIndex = it },
                            onZoom = { bmp -> zoomedBitmap = bmp },
                            onAdd =
                                if (actions != null && doc.capabilities.canEditArtwork && onPickArtwork != null) {
                                    {
                                        onPickArtwork { mime, bytes ->
                                            val role =
                                                if (doc.artworks.any { it.role == "front_cover" }) {
                                                    "back_cover"
                                                } else {
                                                    "front_cover"
                                                }
                                            val op =
                                                buildJsonObject {
                                                    put("op", "add")
                                                    put("role", role)
                                                    put("mime", mime)
                                                    put("description", "")
                                                    put(
                                                        "bytes",
                                                        JsonArray(bytes.map { JsonPrimitive(it.toInt() and 0xFF) }),
                                                    )
                                                }
                                            val payload = FileInfoEditPayload(artworkOps = listOf(op)).toJsonString()
                                            scope.launch {
                                                saving = true
                                                withContext(Dispatchers.Default) {
                                                    actions.saveEdit(location, payload)
                                                }.fold(
                                                    onSuccess = { updated ->
                                                        artBitmaps.clear()
                                                        info = updated
                                                        selectedArtIndex = (updated.artworks.size - 1).coerceAtLeast(0)
                                                        updated.artworks.getOrNull(selectedArtIndex)?.let { slot ->
                                                            decodeImageBitmap(bytes)?.let { artBitmaps[slot.id] = it }
                                                        }
                                                        statusMessage = "Artwork added" to false
                                                        onSaved?.invoke(updated)
                                                    },
                                                    onFailure = {
                                                        statusMessage = (it.message ?: "Add artwork failed") to true
                                                    },
                                                )
                                                saving = false
                                            }
                                        }
                                    }
                                } else {
                                    null
                                },
                            onReplace =
                                if (actions != null && doc.capabilities.canEditArtwork && onPickArtwork != null) {
                                    { embIdx ->
                                        val curRole =
                                            doc.artworks.firstOrNull { it.embeddedIndex == embIdx }?.role
                                                ?: "front_cover"
                                        onPickArtwork { mime, bytes ->
                                            val op =
                                                buildJsonObject {
                                                    put("op", "replace")
                                                    put("index", embIdx)
                                                    put("role", curRole)
                                                    put("mime", mime)
                                                    put("description", "")
                                                    put(
                                                        "bytes",
                                                        JsonArray(bytes.map { JsonPrimitive(it.toInt() and 0xFF) }),
                                                    )
                                                }
                                            val payload = FileInfoEditPayload(artworkOps = listOf(op)).toJsonString()
                                            scope.launch {
                                                saving = true
                                                withContext(Dispatchers.Default) {
                                                    actions.saveEdit(location, payload)
                                                }.fold(
                                                    onSuccess = { updated ->
                                                        artBitmaps.clear()
                                                        info = updated
                                                        updated.artworks.getOrNull(selectedArtIndex)?.let { slot ->
                                                            decodeImageBitmap(bytes)?.let { artBitmaps[slot.id] = it }
                                                        }
                                                        statusMessage = "Artwork replaced" to false
                                                        onSaved?.invoke(updated)
                                                    },
                                                    onFailure = {
                                                        statusMessage = (it.message ?: "Replace failed") to true
                                                    },
                                                )
                                                saving = false
                                            }
                                        }
                                    }
                                } else {
                                    null
                                },
                            onChangeRole = { embIdx -> rolePickerIndex = embIdx },
                            onRemove = { embIdx ->
                                if (actions != null && doc.capabilities.canEditArtwork) {
                                    val op =
                                        buildJsonObject {
                                            put("op", "remove")
                                            put("index", embIdx)
                                        }
                                    val payload = FileInfoEditPayload(artworkOps = listOf(op)).toJsonString()
                                    scope.launch {
                                        withContext(Dispatchers.Default) {
                                            actions.saveEdit(location, payload)
                                        }.fold(
                                            onSuccess = {
                                                artBitmaps.clear()
                                                info = it
                                                selectedArtIndex = 0
                                                statusMessage = "Removed artwork" to false
                                                onSaved?.invoke(it)
                                            },
                                            onFailure = { statusMessage = (it.message ?: "Remove failed") to true },
                                        )
                                    }
                                }
                            },
                            onSave =
                                if (actions != null && onSaveArtwork != null) {
                                    { art ->
                                        scope.launch {
                                            val bytes =
                                                withContext(Dispatchers.Default) {
                                                    runCatching { actions.artworkBytes(location, art.id) }.getOrNull()
                                                }
                                            if (bytes != null && bytes.isNotEmpty()) {
                                                val (name, mime) = artworkExportNameAndMime(doc, art)
                                                onSaveArtwork(name, mime, bytes)
                                            } else {
                                                statusMessage = "Artwork bytes unavailable" to true
                                            }
                                        }
                                    }
                                } else {
                                    null
                                },
                            onShare =
                                if (actions != null && onShareArtwork != null) {
                                    { art ->
                                        scope.launch {
                                            val bytes =
                                                withContext(Dispatchers.Default) {
                                                    runCatching { actions.artworkBytes(location, art.id) }.getOrNull()
                                                }
                                            if (bytes != null && bytes.isNotEmpty()) {
                                                val (name, mime) = artworkExportNameAndMime(doc, art)
                                                onShareArtwork(name, mime, bytes)
                                            } else {
                                                statusMessage = "Artwork bytes unavailable" to true
                                            }
                                        }
                                    }
                                } else {
                                    null
                                },
                        )

                    MobileInfoTab.Lyrics ->
                        LyricsTabContent(
                            doc = doc,
                            editing = editing,
                            draft = lyricsDraft,
                            showTimestamps = showTimestamps,
                            onDraftChange = { lyricsDraft = it },
                            onToggleTimestamps = { showTimestamps = !showTimestamps },
                            onCopied = { statusMessage = "Copied lyrics" to false },
                        )

                    MobileInfoTab.Technical ->
                        TechnicalTabContent(
                            doc = doc,
                            rawExpanded = rawExpanded,
                            onToggleRaw = { rawExpanded = !rawExpanded },
                            onCopied = { statusMessage = "Copied to clipboard" to false },
                        )
                }
            }

            // Slim Status / Read-only Footer
            val footer =
                statusMessage
                    ?: if (
                        !doc.capabilities.canEditAnything &&
                        onRequestWriteAccess == null &&
                        doc.capabilities.readOnlyReason.isNotEmpty()
                    ) {
                        doc.capabilities.readOnlyReason to false
                    } else {
                        null
                    }
            if (footer != null) {
                HorizontalDivider(color = palette.edge)
                Text(
                    text = footer.first,
                    color = if (footer.second) Color(0xFFEF4444) else palette.accent,
                    fontSize = AlpacaTokens.Type.caption,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                )
            }
        }
    }

    // Full-screen artwork lightbox zoom
    zoomedBitmap?.let { bmp ->
        Dialog(
            onDismissRequest = { zoomedBitmap = null },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Box(
                modifier =
                    Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.88f))
                        .clickable { zoomedBitmap = null }
                        .padding(24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Image(
                    bitmap = bmp,
                    contentDescription = null,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)),
                )
            }
        }
    }

    // Artwork Role picker
    rolePickerIndex?.let { embIdx ->
        AlpacaChoiceDialog(
            title = "Artwork Type",
            options = ArtworkRoleChoices,
            onSelect = { roleKey ->
                rolePickerIndex = null
                if (actions != null) {
                    val op =
                        buildJsonObject {
                            put("op", "set_role")
                            put("index", embIdx)
                            put("role", roleKey)
                        }
                    val payload = FileInfoEditPayload(artworkOps = listOf(op)).toJsonString()
                    scope.launch {
                        withContext(Dispatchers.Default) {
                            actions.saveEdit(location, payload)
                        }.onSuccess {
                            info = it
                            statusMessage = "Updated artwork type" to false
                            onSaved?.invoke(it)
                        }
                    }
                }
            },
            onDismiss = { rolePickerIndex = null },
        )
    }
}

@Composable
private fun AccessNoticeCard(
    message: String,
    actionLabel: String?,
    onAction: (() -> Unit)?,
) {
    val palette = LocalAlpacaPalette.current
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(palette.accentSoft)
                .border(1.dp, palette.accent.copy(alpha = 0.35f), RoundedCornerShape(10.dp))
                .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = message,
            color = palette.text,
            fontSize = 12.5.sp,
            lineHeight = 17.sp,
        )
        if (!actionLabel.isNullOrBlank() && onAction != null) {
            CompactActionChip(
                label = actionLabel,
                primary = true,
                enabled = true,
                onClick = onAction,
            )
        }
    }
}

@Composable
private fun HeroHeader(
    doc: FileInfoVm,
    loading: Boolean,
    heroBitmap: ImageBitmap?,
    onArtClick: () -> Unit,
    onClose: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .background(palette.card)
                .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier =
                Modifier
                    .size(72.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.control)
                    .border(1.dp, palette.edge, RoundedCornerShape(10.dp))
                    .clickable(onClick = onArtClick),
            contentAlignment = Alignment.Center,
        ) {
            if (heroBitmap != null) {
                Image(
                    bitmap = heroBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                // Minimalist vinyl placeholder
                Box(
                    modifier =
                        Modifier
                            .size(44.dp)
                            .clip(CircleShape)
                            .border(1.5.dp, palette.edge, CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier =
                            Modifier
                                .size(12.dp)
                                .clip(CircleShape)
                                .background(palette.window),
                    )
                }
            }
            if (doc.artworks.size > 1) {
                Text(
                    text = "1/${doc.artworks.size}",
                    color = Color.White,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold,
                    modifier =
                        Modifier
                            .align(Alignment.BottomEnd)
                            .padding(4.dp)
                            .clip(RoundedCornerShape(4.dp))
                            .background(Color.Black.copy(alpha = 0.72f))
                            .padding(horizontal = 4.dp, vertical = 1.dp),
                )
            }
        }

        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = doc.titleOrName(),
                    color = palette.text,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    text = "✕",
                    color = palette.dim,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier =
                        Modifier
                            .clip(CircleShape)
                            .clickable(onClick = onClose)
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
            val sub = if (loading) "Loading details…" else doc.subtitle().ifEmpty { doc.location }
            Text(
                text = sub,
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()).padding(top = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                CompactPill(doc.sourceBadge(), palette.accentSoft, palette.accent)
                doc.qualityPills().forEach { pill ->
                    CompactPill(pill, palette.control, palette.dim)
                }
            }
        }
    }
}

@Composable
private fun TabAndActionBar(
    tabs: List<MobileInfoTab>,
    activeTab: MobileInfoTab,
    artCount: Int,
    editing: Boolean,
    saving: Boolean,
    canEdit: Boolean,
    onSelectTab: (MobileInfoTab) -> Unit,
    onStartEdit: () -> Unit,
    onCancelEdit: () -> Unit,
    onSave: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .background(palette.window)
                .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            tabs.forEach { tab ->
                val selected = tab == activeTab
                val label =
                    when (tab) {
                        MobileInfoTab.Tags -> "Tags"
                        MobileInfoTab.Artwork -> if (artCount > 0) "Art ($artCount)" else "Art"
                        MobileInfoTab.Lyrics -> "Lyrics"
                        MobileInfoTab.Technical -> "Tech"
                    }
                val shape = RoundedCornerShape(8.dp)
                Text(
                    text = label,
                    color = if (selected) palette.accent else palette.dim,
                    fontSize = 12.5.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    modifier =
                        Modifier
                            .clip(shape)
                            .background(if (selected) palette.accentSoft else Color.Transparent)
                            .then(
                                if (selected) Modifier.border(1.dp, palette.accent.copy(alpha = 0.45f), shape)
                                else Modifier,
                            ).clickable { onSelectTab(tab) }
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        if (editing) {
            CompactActionChip("Cancel", primary = false, enabled = !saving, onClick = onCancelEdit)
            Spacer(Modifier.width(6.dp))
            CompactActionChip(
                if (saving) "Saving…" else "Save",
                primary = true,
                enabled = !saving,
                onClick = onSave,
            )
        } else if (canEdit) {
            CompactActionChip("Edit", primary = false, enabled = true, onClick = onStartEdit)
        }
    }
}

@Composable
private fun TagsViewContent(
    doc: FileInfoVm,
    onCopied: () -> Unit,
    onRate: (Int) -> Unit,
    onToggleFavorite: (Boolean) -> Unit,
    onGuessStart: (() -> Unit)?,
) {
    val palette = LocalAlpacaPalette.current
    val clipboard = LocalClipboardManager.current

    val coreRows =
        CoreTagFields.mapNotNull { (k, label, _) ->
            val v = doc.tag(k)
            if (v.isNotEmpty()) label to v else null
        }
    val knownKeys = (CoreTagFields.map { it.first } + ExtendedTagFields.map { it.first }).toSet()
    val extendedRows =
        ExtendedTagFields.mapNotNull { (k, label) ->
            val v = doc.tag(k)
            if (v.isNotEmpty()) label to v else null
        } +
            doc.tags
                .filter { (k, v) -> k !in knownKeys && v.isNotBlank() }
                .map { (k, v) -> k.replace('_', ' ').replaceFirstChar { it.uppercase() } to v }

    if (coreRows.isEmpty() && extendedRows.isEmpty()) {
        Column(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.card)
                    .border(1.dp, palette.edge, RoundedCornerShape(10.dp))
                    .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = "No metadata tags found in this file.",
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
            if (onGuessStart != null) {
                CompactActionChip("Guess from Filename", primary = false, enabled = true, onClick = onGuessStart)
            }
        }
    } else {
        if (coreRows.isNotEmpty()) {
            KeyValueCard(rows = coreRows) { valText ->
                clipboard.setText(AnnotatedString(valText))
                onCopied()
            }
        }
        if (extendedRows.isNotEmpty()) {
            SectionLabel("Extended")
            KeyValueCard(rows = extendedRows) { valText ->
                clipboard.setText(AnnotatedString(valText))
                onCopied()
            }
        }
    }

    if (doc.stats.playCount > 0 || doc.stats.rating > 0 || doc.stats.favorite != null ||
        doc.capabilities.canRate || doc.capabilities.canFavorite
    ) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.card)
                    .border(1.dp, palette.edge, RoundedCornerShape(10.dp))
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (doc.stats.playCount > 0) {
                Text("Plays: ${doc.stats.playCount}", color = palette.dim, fontSize = 12.5.sp)
            }
            if (doc.capabilities.canRate || doc.stats.rating > 0) {
                val stars = ((doc.stats.rating + 10) / 20).coerceIn(0, 5)
                Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    for (s in 1..5) {
                        val lit = s <= stars
                        Text(
                            text = if (lit) "★" else "☆",
                            color = if (lit) palette.accent else palette.dim,
                            fontSize = 16.sp,
                            modifier =
                                if (doc.capabilities.canRate) {
                                    Modifier.clickable {
                                        val next = if (s * 20 == doc.stats.rating) 0 else s * 20
                                        onRate(next)
                                    }
                                } else {
                                    Modifier
                                },
                        )
                    }
                }
            }
            if (doc.capabilities.canFavorite || doc.stats.favorite != null) {
                val fav = doc.stats.favorite == true
                CompactActionChip(
                    label = if (fav) "♥ Favorited" else "♡ Favorite",
                    primary = fav,
                    enabled = doc.capabilities.canFavorite,
                    onClick = { onToggleFavorite(!fav) },
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TagsEditContent(
    doc: FileInfoVm,
    visibleKeys: List<String>,
    drafts: MutableMap<String, String>,
    canGuess: Boolean,
    onAddKey: (String) -> Unit,
    onGuessFilename: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val labelMap =
        remember {
            (CoreTagFields.map { it.first to it.second } + ExtendedTagFields).toMap()
        }
    val compactKeys = remember { setOf("track", "tracktotal", "disc", "disctotal", "year", "genre", "bpm", "key") }
    val editableSet = remember(doc) { doc.capabilities.editableFields.toSet() }

    if (canGuess) {
        CompactActionChip("Guess from Filename", primary = false, enabled = true, onClick = onGuessFilename)
    }

    var idx = 0
    while (idx < visibleKeys.size) {
        val k1 = visibleKeys[idx]
        val k2 = visibleKeys.getOrNull(idx + 1)
        if (k1 in compactKeys && k2 != null && k2 in compactKeys) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                AlpacaTextField(
                    value = drafts[k1] ?: "",
                    onValueChange = { drafts[k1] = it },
                    label = labelMap[k1] ?: k1,
                    enabled = k1 in editableSet || doc.capabilities.canEditCustomTags,
                    modifier = Modifier.weight(1f),
                )
                AlpacaTextField(
                    value = drafts[k2] ?: "",
                    onValueChange = { drafts[k2] = it },
                    label = labelMap[k2] ?: k2,
                    enabled = k2 in editableSet || doc.capabilities.canEditCustomTags,
                    modifier = Modifier.weight(1f),
                )
            }
            idx += 2
        } else {
            AlpacaTextField(
                value = drafts[k1] ?: "",
                onValueChange = { drafts[k1] = it },
                label = labelMap[k1] ?: k1,
                enabled = k1 in editableSet || doc.capabilities.canEditCustomTags,
            )
            idx += 1
        }
    }

    val remaining =
        ExtendedTagFields.filter { (k, _) ->
            k !in visibleKeys && (k in editableSet || doc.capabilities.canEditCustomTags)
        }
    if (remaining.isNotEmpty()) {
        SectionLabel("Add field")
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            remaining.forEach { (k, lbl) ->
                Text(
                    text = "+ $lbl",
                    color = palette.text,
                    fontSize = 12.sp,
                    modifier =
                        Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.control)
                            .border(1.dp, palette.edge, RoundedCornerShape(999.dp))
                            .clickable { onAddKey(k) }
                            .padding(horizontal = 10.dp, vertical = 5.dp),
                )
            }
        }
    }
}

@Composable
private fun ArtworkTabContent(
    doc: FileInfoVm,
    bitmaps: Map<String, ImageBitmap>,
    selectedIndex: Int,
    onSelectIndex: (Int) -> Unit,
    onZoom: (ImageBitmap) -> Unit,
    onAdd: (() -> Unit)?,
    onReplace: ((Int) -> Unit)?,
    onChangeRole: (Int) -> Unit,
    onRemove: (Int) -> Unit,
    onSave: ((ArtworkInfoVm) -> Unit)?,
    onShare: ((ArtworkInfoVm) -> Unit)?,
) {
    val palette = LocalAlpacaPalette.current
    if (doc.artworks.isEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                text = "No embedded or folder artwork found.",
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
            if (doc.capabilities.canEditArtwork && onAdd != null) {
                CompactActionChip(
                    label = "+ Add Artwork",
                    primary = true,
                    enabled = true,
                    onClick = onAdd,
                )
            }
        }
        return
    }
    val art = doc.artworks[selectedIndex]
    val bmp = bitmaps[art.id]

    Box(
        modifier =
            Modifier
                .fillMaxWidth()
                .height(220.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(palette.card)
                .border(1.dp, palette.edge, RoundedCornerShape(12.dp))
                .clickable(enabled = bmp != null) { bmp?.let(onZoom) },
        contentAlignment = Alignment.Center,
    ) {
        if (bmp != null) {
            Image(
                bitmap = bmp,
                contentDescription = art.roleLabel(),
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text("Loading image…", color = palette.dim, fontSize = 12.5.sp)
        }
    }

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.horizontalScroll(rememberScrollState()),
    ) {
        CompactPill(art.roleLabel(), palette.accentSoft, palette.accent)
        CompactPill(art.originLabel(), palette.control, palette.dim)
        val details = art.detailsSummary()
        if (details.isNotEmpty()) {
            Text(details, color = palette.dim, fontSize = 12.sp)
        }
    }

    if (doc.artworks.size > 1) {
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            doc.artworks.forEachIndexed { idx, slot ->
                val isSel = idx == selectedIndex
                val thumb = bitmaps[slot.id]
                Box(
                    modifier =
                        Modifier
                            .size(52.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(palette.control)
                            .border(
                                if (isSel) 2.dp else 1.dp,
                                if (isSel) palette.accent else palette.edge,
                                RoundedCornerShape(8.dp),
                            ).clickable { onSelectIndex(idx) },
                    contentAlignment = Alignment.Center,
                ) {
                    if (thumb != null) {
                        Image(
                            bitmap = thumb,
                            contentDescription = slot.roleLabel(),
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Text(slot.roleLabel().take(2), color = palette.dim, fontSize = 11.sp)
                    }
                }
            }
        }
    }

    val hasEditButtons = doc.capabilities.canEditArtwork && (onAdd != null || (art.isEmbedded && art.embeddedIndex != null))
    if (hasEditButtons || onShare != null || onSave != null) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        ) {
            if (onShare != null) {
                CompactActionChip(
                    label = "Share",
                    primary = false,
                    enabled = true,
                    onClick = { onShare(art) },
                )
            }
            if (onSave != null) {
                CompactActionChip(
                    label = "Save",
                    primary = false,
                    enabled = true,
                    onClick = { onSave(art) },
                )
            }
            if (doc.capabilities.canEditArtwork && onAdd != null) {
                CompactActionChip(
                    label = "+ Add",
                    primary = false,
                    enabled = true,
                    onClick = onAdd,
                )
            }
            if (doc.capabilities.canEditArtwork && art.isEmbedded && art.embeddedIndex != null) {
                if (onReplace != null) {
                    CompactActionChip(
                        label = "Replace",
                        primary = false,
                        enabled = true,
                        onClick = { onReplace(art.embeddedIndex) },
                    )
                }
                CompactActionChip(
                    label = "Type ▾",
                    primary = false,
                    enabled = true,
                    onClick = { onChangeRole(art.embeddedIndex) },
                )
                CompactActionChip(
                    label = "Remove",
                    primary = false,
                    enabled = true,
                    onClick = { onRemove(art.embeddedIndex) },
                )
            }
        }
    }
}

private fun artworkExportNameAndMime(
    doc: FileInfoVm,
    art: ArtworkInfoVm,
): Pair<String, String> {
    val mime = art.mime.ifBlank { "image/jpeg" }
    val ext =
        when (mime.lowercase()) {
            "image/png" -> "png"
            "image/webp" -> "webp"
            "image/gif" -> "gif"
            else -> "jpg"
        }
    val base = doc.tag("album").ifBlank { doc.titleOrName() }.ifBlank { "artwork" }
    val role = art.roleLabel().replace("/", "-").trim()
    val safe = "$base - $role".replace(Regex("[^A-Za-z0-9._\\- ]"), "_").trim()
    return "$safe.$ext" to mime
}

@Composable
private fun LyricsTabContent(
    doc: FileInfoVm,
    editing: Boolean,
    draft: String,
    showTimestamps: Boolean,
    onDraftChange: (String) -> Unit,
    onToggleTimestamps: () -> Unit,
    onCopied: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val clipboard = LocalClipboardManager.current
    val lyrics = doc.lyrics

    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (lyrics != null) {
            if (lyrics.origin.isNotEmpty()) {
                CompactPill(lyrics.origin, palette.control, palette.dim)
            }
            if (lyrics.synced.isNotEmpty()) {
                CompactPill("Synced LRC", palette.accentSoft, palette.accent)
            }
        }
        Spacer(Modifier.weight(1f))
        if (!editing && lyrics != null && !lyrics.isEmpty) {
            if (lyrics.synced.isNotEmpty()) {
                CompactActionChip(
                    if (showTimestamps) "Timestamps ✓" else "Timestamps",
                    primary = false,
                    enabled = true,
                    onClick = onToggleTimestamps,
                )
            }
            CompactActionChip("Copy", primary = false, enabled = true) {
                val text = if (showTimestamps && lyrics.synced.isNotEmpty()) lyrics.editableText() else lyrics.text
                clipboard.setText(AnnotatedString(text))
                onCopied()
            }
        }
    }

    if (editing && doc.capabilities.canEditLyrics) {
        Box(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 180.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.control)
                    .border(1.dp, palette.accent, RoundedCornerShape(10.dp))
                    .padding(12.dp),
        ) {
            if (draft.isEmpty()) {
                Text(
                    text = "Type or paste lyrics (plain text or [mm:ss.xx] LRC timestamps)…",
                    color = palette.dim,
                    fontSize = 13.sp,
                )
            }
            BasicTextField(
                value = draft,
                onValueChange = onDraftChange,
                textStyle = TextStyle(color = palette.text, fontSize = 13.sp, lineHeight = 20.sp),
                cursorBrush = SolidColor(palette.accent),
                modifier = Modifier.fillMaxWidth().heightIn(min = 160.dp),
            )
        }
        return
    }

    if (lyrics == null || lyrics.isEmpty) {
        Text("No lyrics available for this track.", color = palette.dim, fontSize = 13.sp)
        return
    }

    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(palette.card)
                .border(1.dp, palette.edge, RoundedCornerShape(10.dp))
                .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (lyrics.synced.isNotEmpty()) {
            lyrics.synced.forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (showTimestamps) {
                        Text(
                            text = line.formattedStamp(),
                            color = palette.accent,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                    Text(text = line.text, color = palette.text, fontSize = 13.sp, lineHeight = 19.sp)
                }
            }
        } else {
            Text(text = lyrics.text, color = palette.text, fontSize = 13.sp, lineHeight = 20.sp)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TechnicalTabContent(
    doc: FileInfoVm,
    rawExpanded: Boolean,
    onToggleRaw: () -> Unit,
    onCopied: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val clipboard = LocalClipboardManager.current
    val t = doc.technical

    val specs =
        buildList {
            if (t.codec.isNotEmpty()) add("Codec" to t.codec)
            if (t.container.isNotEmpty()) add("Container" to t.container)
            if (t.profile.isNotEmpty()) add("Profile" to t.profile)
            val kbps = if (t.bitrateKbps > 0) t.bitrateKbps else t.overallBitrateKbps
            if (kbps > 0) add("Bitrate" to "$kbps kbps")
            if (t.sampleRate > 0) add("Sample Rate" to "${formatSampleRate(t.sampleRate)} (${t.sampleRate} Hz)")
            if (t.bitDepth > 0) add("Bit Depth" to "${t.bitDepth}-bit")
            if (t.channels > 0) {
                val layout = t.channelLayout.ifEmpty { if (t.channels == 1) "Mono" else "Stereo" }
                add("Channels" to "${t.channels} ($layout)")
            }
            if (t.lengthMs > 0) add("Duration" to formatTrackDuration(t.lengthMs))
            if (t.fileSize > 0) add("File Size" to formatByteSize(t.fileSize))
            if (t.encoder.isNotEmpty()) add("Encoder" to t.encoder)
        }
    if (specs.isNotEmpty()) {
        SectionLabel("Audio & Container")
        KeyValueCard(rows = specs) { v ->
            clipboard.setText(AnnotatedString(v))
            onCopied()
        }
    }

    val loudness =
        buildList {
            if (t.replayGainTrack.isNotEmpty()) add("Track Gain" to t.replayGainTrack)
            if (t.replayGainTrackPeak.isNotEmpty()) add("Track Peak" to t.replayGainTrackPeak)
            if (t.replayGainAlbum.isNotEmpty()) add("Album Gain" to t.replayGainAlbum)
            if (t.replayGainAlbumPeak.isNotEmpty()) add("Album Peak" to t.replayGainAlbumPeak)
        }
    if (loudness.isNotEmpty()) {
        SectionLabel("Loudness / ReplayGain")
        KeyValueCard(rows = loudness) { v ->
            clipboard.setText(AnnotatedString(v))
            onCopied()
        }
    }

    if (t.tagFormats.isNotEmpty()) {
        SectionLabel("Tag Formats")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            t.tagFormats.forEach { fmt -> CompactPill(fmt, palette.card, palette.text) }
        }
    }

    val loc = t.serverPath.ifEmpty { doc.location }
    if (loc.isNotEmpty()) {
        SectionLabel("Location")
        Column(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.card)
                    .border(1.dp, palette.edge, RoundedCornerShape(10.dp))
                    .padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(text = loc, color = palette.text, fontSize = 12.sp, lineHeight = 17.sp)
            CompactActionChip("Copy Path", primary = false, enabled = true) {
                clipboard.setText(AnnotatedString(loc))
                onCopied()
            }
        }
    }

    val rawPairs = doc.rawTags.mapNotNull { pair -> if (pair.size >= 2) pair[0] to pair[1] else null }
    if (rawPairs.isNotEmpty()) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.card)
                    .border(1.dp, palette.edge, RoundedCornerShape(8.dp))
                    .clickable(onClick = onToggleRaw)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "${if (rawExpanded) "▾" else "▸"} Raw Tags (${rawPairs.size})",
                color = palette.text,
                fontSize = 12.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
        if (rawExpanded) {
            KeyValueCard(rows = rawPairs) { v ->
                clipboard.setText(AnnotatedString(v))
                onCopied()
            }
        }
    }
}

@Composable
private fun SectionLabel(text: String) {
    val palette = LocalAlpacaPalette.current
    Text(
        text = text,
        color = palette.dim,
        fontSize = 11.5.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(start = 2.dp),
    )
}

@Composable
private fun KeyValueCard(
    rows: List<Pair<String, String>>,
    onRowClick: (String) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(palette.card)
                .border(1.dp, palette.edge, RoundedCornerShape(10.dp)),
    ) {
        rows.forEachIndexed { idx, (label, value) ->
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .clickable { onRowClick(value) }
                        .padding(horizontal = 12.dp, vertical = 9.dp)
                        .testTag("info.$label"),
                verticalAlignment = Alignment.Top,
            ) {
                Text(
                    text = label,
                    color = palette.dim,
                    fontSize = 12.5.sp,
                    modifier = Modifier.width(104.dp),
                )
                Text(
                    text = value,
                    color = palette.text,
                    fontSize = 13.sp,
                    modifier = Modifier.weight(1f),
                )
            }
            if (idx < rows.lastIndex) {
                HorizontalDivider(color = palette.edge.copy(alpha = 0.5f))
            }
        }
    }
}

@Composable
private fun CompactPill(
    label: String,
    bg: Color,
    fg: Color,
) {
    Text(
        text = label,
        color = fg,
        fontSize = 11.sp,
        fontWeight = FontWeight.SemiBold,
        maxLines = 1,
        modifier =
            Modifier
                .clip(RoundedCornerShape(6.dp))
                .background(bg)
                .padding(horizontal = 7.dp, vertical = 2.dp),
    )
}

@Composable
private fun CompactActionChip(
    label: String,
    primary: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(8.dp)
    val bg =
        when {
            primary && enabled -> palette.accent
            else -> palette.control
        }
    val fg =
        when {
            primary && enabled -> palette.onAccent
            !enabled -> palette.dim.copy(alpha = 0.5f)
            else -> palette.text
        }
    Text(
        text = label,
        color = fg,
        fontSize = 12.sp,
        fontWeight = if (primary) FontWeight.SemiBold else FontWeight.Medium,
        modifier =
            Modifier
                .clip(shape)
                .background(bg)
                .then(if (!primary) Modifier.border(1.dp, palette.edge, shape) else Modifier)
                .clickable(enabled = enabled, onClick = onClick)
                .padding(horizontal = 10.dp, vertical = 6.dp),
    )
}
