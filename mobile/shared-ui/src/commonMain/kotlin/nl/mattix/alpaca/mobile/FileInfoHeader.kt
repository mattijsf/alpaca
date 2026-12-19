// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun FileInfoHeader(
    doc: FileInfoVm,
    sourceIcon: ImageBitmap?,
    rating: Int,
    showRating: Boolean,
    onRate: ((Int) -> Unit)?,
    heroBitmap: ImageBitmap?,
    artAvailable: Boolean,
    onArtClick: () -> Unit,
    onClose: () -> Unit,
) {
    val p = LocalAlpacaPalette.current
    val skin = LocalFileInfoSkin.current
    BoxWithConstraints(Modifier.fillMaxWidth().background(if (skin == null) p.window else p.card)) {
        val compact = maxHeight < 485.dp
        val headerWidth = maxWidth
        val sleeveSize = if (compact) 68.dp else (maxWidth * 0.36f).coerceIn(100.dp, 168.dp)
        Column {
            Row(
                Modifier.fillMaxWidth().height(if (compact) 42.dp else 50.dp)
                    .then(if (skin != null) Modifier.infoFace(skin.face) else Modifier.background(p.card))
                    .padding(start = 13.dp, end = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                skin?.brand?.takeUnless { compact && showRating && headerWidth < 490.dp }?.let {
                    val width = (28f * it.width / it.height).coerceAtMost(105f)
                    Image(it, contentDescription = null, modifier = Modifier.size(width.dp, 28.dp))
                    Spacer(Modifier.width(14.dp))
                }
                Text(
                    if (skin == null) "File info" else "FILE INFO",
                    color = if (skin == null) p.text else p.dim,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.7.sp,
                    fontSize = if (skin == null) 16.sp else 12.sp,
                    maxLines = 1,
                    modifier = Modifier.weight(1f),
                )
                if (compact && showRating) {
                    RatingKeys(rating, onRate, Modifier.width((headerWidth * 0.53f).coerceAtMost(220.dp)))
                }
                if (skin == null) {
                    Box(
                        Modifier.size(46.dp).clip(CircleShape).clickable(onClick = onClose)
                            .semantics { contentDescription = "Close file info" }.testTag("info.close"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("×", fontSize = 25.sp, color = p.text)
                    }
                } else {
                    CloseInfoKey(skin, onClose)
                }
            }
            val recess = RoundedCornerShape(if (skin == null) 0.dp else 6.dp)
            val inset = if (skin == null) Modifier else Modifier.padding(start = 10.dp, end = 10.dp, top = 7.dp)
                .border(1.dp, p.edge, recess).padding(1.dp).border(1.dp, Color.Black, recess)
            Column(inset.fillMaxWidth().clip(recess).background(skin?.glass ?: p.window)) {
                Row(
                    Modifier.fillMaxWidth().padding(if (compact) 6.dp else 10.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    FileInfoSleeve(sleeveSize, heroBitmap, artAvailable, onArtClick)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(if (compact) 1.dp else 5.dp)) {
                        Text(
                            doc.titleOrName(), color = p.text, fontSize = if (compact) 16.sp else 20.sp,
                            lineHeight = if (compact) 19.sp else 24.sp, fontWeight = FontWeight.Bold,
                            maxLines = if (compact) 1 else 3, overflow = TextOverflow.Ellipsis,
                        )
                        val artist = doc.tag("artist")
                        if (artist.isNotEmpty()) {
                            Text(
                                artist, color = p.text, fontSize = 15.sp, lineHeight = 19.sp,
                                fontWeight = FontWeight.Medium, maxLines = if (compact) 1 else 2, overflow = TextOverflow.Ellipsis,
                            )
                        }
                        val release = listOf(doc.tag("album"), doc.tag("year")).filter(String::isNotBlank).joinToString("  ·  ")
                        if (release.isNotEmpty()) {
                            Text(
                                release, color = p.dim, fontSize = 13.sp, lineHeight = 17.sp,
                                maxLines = if (compact) 1 else 2, overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (!compact && showRating) RatingKeys(rating, onRate, Modifier.width(220.dp))
                        if (compact) Text(doc.sourceBadge(), color = p.accent, fontSize = 12.sp, maxLines = 1)
                    }
                }
                if (!compact) SourceReadout(doc, sourceIcon)
            }
        }
    }
}

@Composable
private fun SourceReadout(doc: FileInfoVm, icon: ImageBitmap?) {
    val p = LocalAlpacaPalette.current
    val skin = LocalFileInfoSkin.current
    val t = doc.technical
    val output = doc.source.outputFormat()
    val specs = if (output.isNotEmpty() && t.sampleRate == 0 && t.codec.isEmpty() && t.bitrateKbps == 0) {
        listOf("PCM out") + output
    } else {
        doc.qualityPills(includeDuration = false)
    }
    Box(Modifier.fillMaxWidth().padding(horizontal = 8.dp).height(1.dp).background(p.edge.copy(alpha = 0.55f)))
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Image(icon, contentDescription = null, modifier = Modifier.size(28.dp))
            Spacer(Modifier.width(9.dp))
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    doc.sourceBadge(), color = p.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                )
                val service = doc.source.id.replaceFirstChar { it.uppercase() }
                if (service.isNotBlank() && !service.equals(doc.sourceBadge(), true)) {
                    Text("  /  $service", color = p.dim, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (specs.isNotEmpty()) {
                Text(
                    specs.joinToString("   "), color = skin?.readout ?: p.accent, fontSize = 12.sp,
                    maxLines = 1, modifier = Modifier.horizontalScroll(rememberScrollState()),
                )
            }
        }
        if (t.lengthMs > 0) {
            Box(Modifier.padding(horizontal = 12.dp).width(1.dp).height(26.dp).background(p.edge))
            Text(formatTrackDuration(t.lengthMs), color = p.accent, fontWeight = FontWeight.Medium, fontSize = 23.sp)
        }
    }
}

@Composable
private fun FileInfoSleeve(side: Dp, bitmap: ImageBitmap?, active: Boolean, onArtClick: () -> Unit) {
    val p = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(if (LocalFileInfoSkin.current != null) 1.dp else 5.dp)
    val opacity by animateFloatAsState(if (bitmap != null) 1f else 0f, tween(180), label = "sleeve")
    Box(
        Modifier.size(side).shadow(8.dp, shape).clip(shape).background(p.control)
            .border(1.dp, p.edge.copy(alpha = 0.5f), shape)
            .clickable(enabled = active, onClick = onArtClick).testTag("info.sleeve"),
        contentAlignment = Alignment.Center,
    ) {
        if (bitmap == null) {
            Canvas(Modifier.fillMaxSize(0.72f)) {
                drawCircle(Color.Black.copy(alpha = 0.55f))
                repeat(6) { drawCircle(p.edge, size.width * (0.25f + 0.04f * it), style = androidx.compose.ui.graphics.drawscope.Stroke(1.dp.toPx())) }
                drawCircle(p.accent, size.width * 0.16f)
                drawCircle(p.window, size.width * 0.035f)
            }
        } else {
            Image(bitmap, contentDescription = "Album artwork", contentScale = ContentScale.Crop,
                filterQuality = FilterQuality.Medium, modifier = Modifier.fillMaxSize().graphicsLayer { alpha = opacity })
        }
    }
}
