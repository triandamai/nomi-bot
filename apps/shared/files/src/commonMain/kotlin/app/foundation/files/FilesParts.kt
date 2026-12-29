package app.foundation.files

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.Icons
import app.foundation.designsystem.Shapes
import app.foundation.designsystem.Toast
import app.foundation.designsystem.Tone
import app.foundation.designsystem.Ui
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiDialog
import app.foundation.designsystem.UiDivider
import app.foundation.designsystem.UiIcon
import app.foundation.designsystem.UiIconButton
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiToast
import app.foundation.designsystem.reasonText
import app.foundation.files.resources.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.jetbrains.compose.resources.decodeToImageBitmap
import org.jetbrains.compose.resources.stringResource

/** Attaches files. Not there while nothing can be added. */
@Composable
fun AddFilesButton(viewModel: FilesViewModel) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    var asking by remember { mutableStateOf(false) }
    if (state.canAdd) {
        UiIconButton(Icons.Paperclip, stringResource(Res.string.attach), { if (state.photosApart) asking = true else viewModel.add(photos = false) })
    }
    if (asking) {
        val choose = { photos: Boolean ->
            asking = false
            viewModel.add(photos)
        }
        UiDialog(stringResource(Res.string.attach), { asking = false }) {
            UiCard {
                UiRow(stringResource(Res.string.photos), icon = Icons.Photo, onClick = { choose(true) })
                UiDivider()
                UiRow(stringResource(Res.string.other_files), icon = Icons.File, onClick = { choose(false) })
            }
        }
    }
}

/** The files, or nothing if there are none. */
@Composable
fun FileList(viewModel: FilesViewModel) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    if (state.files.isEmpty()) return
    UiCard(title = stringResource(Res.string.files)) {
        state.files.forEachIndexed { index, file ->
            key(file.id) {
                if (index > 0) UiDivider()
                FileRow(file, viewModel)
            }
        }
    }
}

@Composable
private fun FileRow(file: FileItem, viewModel: FilesViewModel) {
    val failed = file.status == FileStatus.Failed
    // Coming: another device is still sending it.
    val opens = file.status != FileStatus.Coming && file.status != FileStatus.Fetching
    UiRow(
        title = file.name,
        detail = when (file.status) {
            FileStatus.Waiting -> stringResource(Res.string.waiting)
            FileStatus.Sending -> stringResource(Res.string.sending, file.percent)
            FileStatus.Coming -> stringResource(Res.string.coming)
            FileStatus.Fetching -> stringResource(Res.string.fetching, file.percent)
            FileStatus.Failed -> reasonText(file.problem.orEmpty())
            FileStatus.Ready -> sizeText(file.size)
        },
        detailTone = if (failed) Tone.Danger else Tone.Neutral,
        start = { Preview(file, viewModel) },
        onClick = { viewModel.open(file.id) }.takeIf { opens },
    ) {
        Row {
            if (failed) UiIconButton(Icons.Retry, stringResource(Res.string.retry_file, file.name), { viewModel.retry(file.id) })
            UiIconButton(Icons.Close, stringResource(Res.string.remove_file, file.name), { viewModel.remove(file.id) })
        }
    }
}

@Composable
private fun Preview(file: FileItem, viewModel: FilesViewModel) {
    val picture by produceState<ImageBitmap?>(null, file.preview) {
        value = file.preview?.let { viewModel.picture(it) }?.let { bytes ->
            withContext(Dispatchers.Default) { runCatching { bytes.decodeToImageBitmap() }.getOrNull() }
        }
    }
    Box(Modifier.size(40.dp).clip(Shapes.small).background(Ui.colors.surface2), contentAlignment = Alignment.Center) {
        val shown = picture
        if (shown == null) {
            UiIcon(if (file.type.startsWith("image/")) Icons.Photo else Icons.File, size = 20.dp)
        } else {
            Image(shown, null, Modifier.size(40.dp), contentScale = ContentScale.Crop)
        }
    }
}

/** Such as "2.4 MB", with a comma where the language has one. */
@Composable
private fun sizeText(bytes: Long): String {
    val megabyte = 1024 * 1024L
    if (bytes < megabyte) return stringResource(Res.string.kilobytes, ((bytes + 1023) / 1024).coerceAtLeast(1).toInt())
    val tenths = (bytes * 10 + megabyte / 2) / megabyte
    return stringResource(Res.string.megabytes, (tenths / 10).toInt(), (tenths % 10).toInt())
}

/** What happened to a file, with undo after removing one. Put it above the rest of the screen. */
@Composable
fun BoxScope.FilesToast(viewModel: FilesViewModel) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val news = state.news
    val removed = stringResource(Res.string.removed)
    val undo = stringResource(Res.string.undo)
    val failed = (news as? FilesNews.Failed)?.key?.let { key ->
        val megabytes = (state.largest / (1024 * 1024)).toInt()
        if (key == "file_too_large" && megabytes > 0) stringResource(Res.string.too_large, megabytes) else reasonText(key)
    }
    val toast = remember(news, failed) {
        when (news) {
            null -> null
            is FilesNews.Removed -> Toast(removed, undo) { viewModel.undoRemove(news.id) }
            is FilesNews.Failed -> Toast(failed.orEmpty())
        }
    }
    UiToast(toast, viewModel::forgetNews)
}
