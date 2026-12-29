package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import app.devtools.resources.*
import app.devtools.ui.ButtonKind
import app.devtools.ui.Dev
import app.devtools.ui.DevButton
import app.devtools.ui.DevDialog
import app.devtools.ui.DevDivider
import app.devtools.ui.DevField
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevNotice
import app.devtools.ui.DevSkeleton
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.Tone
import app.devtools.ui.code
import app.devtools.ui.colors
import app.devtools.ui.focusRing
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** What this device keeps: how syncing stands, preferences and the database. */
@Composable
internal fun StorageOverview(state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).bottomEdge()
            .padding(horizontal = if (beside) 12.dp else 16.dp, vertical = if (beside) 12.dp else 8.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Tile(state.unsent.toLong(), stringResource(Res.string.unsent), if (state.unsent > 0) Tone.Warn else Tone.Neutral, Modifier.weight(1f))
                Tile(state.problems.toLong(), stringResource(Res.string.problems), if (state.problems > 0) Tone.Danger else Tone.Neutral, Modifier.weight(1f))
                Tile(state.tables.find { it.name == "records" }?.rowCount ?: 0, stringResource(Res.string.records), Tone.Neutral, Modifier.weight(1f))
            }
            DevText(state.deviceLabel, style = Dev.small, color = Dev.colors.text3)
        }
        Column {
            GroupHead(stringResource(Res.string.preferences)) {
                if (state.preferences.isNotEmpty()) {
                    TextAction(stringResource(Res.string.clear_all), { actions.ask(Question.ClearPreferences(state.preferences.size)) }, tone = Tone.Danger)
                }
                TextAction(stringResource(Res.string.add), { actions.changePreference(PreferenceDraft()) })
            }
            if (state.preferences.isEmpty()) DevText(stringResource(Res.string.no_preferences), style = Dev.small, color = Dev.colors.text3)
            state.preferences.forEach { entry ->
                Line(entry.key, entry.value, Icons.Edit) { actions.changePreference(PreferenceDraft(entry.key, entry.value, isNew = false)) }
            }
        }
        Column {
            GroupHead(stringResource(Res.string.tables)) {
                if (state.hasDatabase) TextAction(stringResource(Res.string.run_a_query), { actions.openStorage(StoragePage.Query) })
            }
            if (!state.hasDatabase) DevText(stringResource(Res.string.no_database), style = Dev.small, color = Dev.colors.text3)
            state.tables.forEach { table ->
                val rows = table.rowCount.toInt()
                val chosen = beside && state.storagePage == StoragePage.Table(table.name)
                Line(table.name, pluralStringResource(Res.plurals.rows, rows, rows), Icons.ChevronRight, chosen) { actions.openStorage(StoragePage.Table(table.name)) }
            }
            if (state.databasePath.isNotEmpty()) {
                SelectionContainer(Modifier.padding(top = 8.dp)) { DevText(state.databasePath, style = Dev.small.code, color = Dev.colors.text3) }
            }
        }
    }
}

@Composable
private fun Tile(count: Long, name: String, tone: Tone, modifier: Modifier) {
    Column(
        modifier.background(Dev.colors.surface2, Shapes.medium).semantics(mergeDescendants = true) { }.padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        DevText("$count", style = Dev.large, color = if (tone == Tone.Neutral) Dev.colors.text else tone.colors().second)
        DevText(name, style = Dev.small, color = Dev.colors.text2, maxLines = 1)
    }
}

@Composable
private fun Line(name: String, value: String, icon: ImageVector, chosen: Boolean = false, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val fill = when {
        chosen -> Dev.colors.accentSoft
        hovered -> Dev.colors.surfaceHover
        else -> Color.Transparent
    }
    Column {
        DevDivider()
        Row(
            Modifier.fillMaxWidth()
                .drawBehind {
                    // A little wider than the text, which stays in line with everything else.
                    val beside = 8.dp.toPx()
                    drawRoundRect(fill, Offset(-beside, 0f), Size(size.width + 2 * beside, size.height), CornerRadius(beside))
                }
                .focusRing(Shapes.small).clickable(interaction, null, role = Role.Button, onClick = onClick).heightIn(min = 44.dp).padding(vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DevText(name, Modifier.weight(1f), style = Dev.smallTitle.code, maxLines = 2)
            DevText(value, Modifier.weight(1f), style = Dev.small.code, color = Dev.colors.text2, maxLines = 1, align = TextAlign.End)
            DevIcon(icon, size = 14.dp, color = Dev.colors.text3)
        }
    }
}

@Composable
internal fun PreferenceForm(draft: PreferenceDraft, state: DevToolsState, actions: DevToolsActions) = DevDialog(
    title = if (draft.isNew) stringResource(Res.string.add_preference) else draft.key,
    onClose = { actions.changePreference(null) },
    actions = {
        if (!draft.isNew) DevButton(stringResource(Res.string.delete), { actions.deletePreference(draft.key) }, kind = ButtonKind.Danger)
        DevButton(stringResource(Res.string.save), actions::savePreference, enabled = draft.key.isNotBlank())
    },
) {
    if (draft.isNew) {
        DevField(
            stringResource(Res.string.key),
            draft.key,
            { actions.changePreference(draft.copy(key = it)) },
            hint = if (state.preferences.any { it.key == draft.key.trim() }) stringResource(Res.string.key_exists) else null,
            last = false,
        )
    }
    DevField(stringResource(Res.string.value), draft.value, { actions.changePreference(draft.copy(value = it)) }, onDone = actions::savePreference)
}

@Composable
internal fun StorageDetail(page: StoragePage, state: DevToolsState, actions: DevToolsActions, beside: Boolean) = when (page) {
    is StoragePage.Table -> TableDetail(page.name, state, actions, beside)
    StoragePage.Query -> QueryDetail(state, actions, beside)
}

@Composable
private fun TableDetail(name: String, state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    var menu by remember(name) { mutableStateOf(false) }
    val copy = rememberCopy()
    val result = state.tableResult
    val total = (state.tables.find { it.name == name }?.rowCount ?: 0).toInt()
    val shown = result?.rows?.size ?: 0
    Detail(
        title = name,
        subtitle = if (shown in 1..<total && shown >= PAGE) {
            stringResource(Res.string.newest_of, shown, total)
        } else {
            pluralStringResource(Res.plurals.rows_newest_first, total, total)
        },
        beside = beside,
        onBack = { actions.openStorage(null) },
        end = { DevIconButton(Icons.More, stringResource(Res.string.more), { menu = true }) },
    ) {
        Failure(state)
        when {
            result == null -> repeat(3) { DevSkeleton(Modifier.fillMaxWidth().heightIn(min = 104.dp)) }
            result.rows.isEmpty() -> Nothing(Icons.Database, stringResource(Res.string.table_empty), null)
            else -> result.rows.forEach { row -> RowCard(name, result.columns, row, actions) }
        }
    }
    if (menu) {
        Menu(
            name,
            listOf(
                MenuItem(stringResource(Res.string.copy_all), Icons.Copy) { result?.let { copy(it.asText()) } },
                MenuItem(stringResource(Res.string.clear_table), Icons.Trash, danger = true) { actions.ask(Question.ClearTable(name, total.toLong())) },
            ),
            onClose = { menu = false },
        )
    }
}

/** How many rows are read at once. */
private const val PAGE = 100

/** Ways to call a row, the best first. */
private val NAMES = listOf("name", "workspace_id")

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RowCard(table: String, columns: List<String>, row: SqlRowItem, actions: DevToolsActions) {
    val cells = columns.zip(row.values).filter { it.first != "rowid" }
    val rowid = row.values.getOrNull(columns.indexOf("rowid"))?.toLongOrNull()
    fun cell(column: String) = cells.find { it.first == column }?.second
    val command = table == "outbox"
    val title = when {
        command -> "${cell("feature")}/${cell("method")}"
        else -> cell("id") ?: NAMES.firstNotNullOfOrNull(::cell) ?: cells.firstOrNull()?.second.orEmpty()
    }
    val rest = cells.filter { (_, value) -> value != title }
    // Long values, such as records themselves, on request.
    val short = if (command) emptyList() else rest.filter { (column, value) -> column in SHORT || column !in LONG && value.length <= 20 }.take(3)
    var all by remember(rowid) { mutableStateOf(false) }
    Column(
        Modifier.fillMaxWidth().background(Dev.colors.surface, Shapes.medium).border(1.dp, Dev.colors.border, Shapes.medium)
            .padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(Modifier.heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
            DevText(title, Modifier.weight(1f), style = Dev.title.code, maxLines = 2)
            if (rest.size > short.size) {
                DevIconButton(Icons.ChevronsUpDown, stringResource(if (all) Res.string.show_less_of else Res.string.show_all_of, title), { all = !all })
            }
            if (rowid != null) DevIconButton(Icons.Trash, stringResource(Res.string.delete_what, title), { actions.ask(Question.DeleteRow(table, rowid)) })
        }
        Column(Modifier.padding(end = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val (text, tone) = when {
                command -> stringResource(Res.string.command_waiting, cell("entity_id").orEmpty(), cell("attempts").orEmpty()) to Tone.Warn
                row.state == "conflict" -> stringResource(Res.string.record_conflict, cell("foreign_version") ?: "") to Tone.Danger
                row.state == "refused" -> stringResource(Res.string.record_refused) to Tone.Danger
                row.state == "waiting" -> stringResource(Res.string.record_waiting) to Tone.Warn
                row.state == "synced" -> stringResource(Res.string.record_synced) to Tone.Neutral
                else -> null to Tone.Neutral
            }
            if (text != null) DevText(text, style = Dev.small, color = if (tone == Tone.Neutral) Dev.colors.text2 else tone.colors().second)
            if (all) {
                SelectionContainer { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { rest.forEach { (column, value) -> Fact(column, value) } } }
            } else if (short.isNotEmpty()) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    short.forEach { (column, value) -> Fact(column, value) }
                }
            }
        }
    }
}

private val SHORT = setOf("feature", "version", "foreign_version")
private val LONG = setOf("workspace_id", "entity_id", "command_id")

private fun DbQueryResult.asText() = (listOf(columns) + rows.map { it.values }).joinToString("\n") { it.joinToString("\t") }

@Composable
private fun QueryDetail(state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    var earlier by remember { mutableStateOf(false) }
    val copy = rememberCopy()
    var copies by remember { mutableStateOf(0) }
    Detail(
        title = stringResource(Res.string.run_a_query),
        subtitle = stringResource(Res.string.query_here_only),
        beside = beside,
        onBack = { actions.openStorage(null) },
        isCode = false,
        end = {
            DevIconButton(Icons.History, stringResource(Res.string.earlier_queries), { earlier = true }, enabled = state.earlierSql.isNotEmpty())
        },
    ) {
        Failure(state)
        DevField(
            label = stringResource(Res.string.query),
            value = state.sql,
            onChange = actions::setSql,
            hint = stringResource(Res.string.query_hint),
            lines = 3..10,
        )
        DevButton(stringResource(Res.string.run_query), actions::runSql, Modifier.fillMaxWidth(), enabled = state.sql.isNotBlank())
        val result = state.sqlResult
        when {
            result == null -> Unit
            // A mistake in what was just typed. The database says best where it is.
            result.error.isNotEmpty() -> Column(Modifier.fillMaxWidth().background(Dev.colors.dangerSoft, Shapes.medium).padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                DevText(stringResource(Res.string.query_wrong), style = Dev.title, color = Dev.colors.danger)
                DevText(result.error, style = Dev.small.code)
            }
            result.columns.isEmpty() -> {
                val changed = result.affectedRows.toInt()
                DevNotice(pluralStringResource(Res.plurals.rows_changed, changed, changed), tone = Tone.Accent, icon = Icons.Check)
            }
            else -> Column {
                GroupHead(pluralStringResource(Res.plurals.rows_in, result.rows.size, result.rows.size, durationText(result.durationMs))) {
                    TextAction(stringResource(if (justCopied(copies)) Res.string.copied else Res.string.copy), { copy(result.asText()); copies++ })
                }
                ResultTable(result)
            }
        }
        DevNotice(stringResource(Res.string.query_asks), tone = Tone.Warn, icon = Icons.Warning)
    }
    if (earlier) {
        Menu(
            stringResource(Res.string.earlier_queries),
            state.earlierSql.map { sql -> MenuItem(sql) { actions.setSql(sql) } },
            onClose = { earlier = false },
            isCode = true,
        )
    }
}

@Composable
private fun ResultTable(result: DbQueryResult) {
    BoxWithConstraints(Modifier.fillMaxWidth().clip(Shapes.small).border(1.dp, Dev.colors.border, Shapes.small)) {
        val wide = max(maxWidth, 136.dp * result.columns.size + 8.dp)
        Column(Modifier.horizontalScroll(rememberScrollState())) {
            val width = Modifier.width(wide)
            @Composable
            fun line(values: List<String>, head: Boolean) = Row(
                width.then(if (head) Modifier.background(Dev.colors.surface2) else Modifier).padding(horizontal = 12.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                values.forEach { DevText(it, Modifier.weight(1f), style = if (head) Dev.smallTitle.code else Dev.small.code, maxLines = 6) }
            }
            line(result.columns, head = true)
            result.rows.forEach {
                DevDivider(width)
                line(it.values, head = false)
            }
        }
    }
}
