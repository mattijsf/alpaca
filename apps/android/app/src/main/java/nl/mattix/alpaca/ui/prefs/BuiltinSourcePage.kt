// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.shared.SignInCancellation
import nl.mattix.alpaca.core.shared.SourceField
import nl.mattix.alpaca.core.shared.SourceSetting
import nl.mattix.alpaca.core.shared.SourceSettingValue
import nl.mattix.alpaca.core.shared.SourceSignInStep
import nl.mattix.alpaca.state.BuiltinExtraSource
import java.io.IOException

/**
 * Preferences page for an in-process built-in Rust music source: account sign-in (form fields or
 * browser/code linking), source settings, and a button to remove the source.
 */
@Composable
internal fun BuiltinSourcePage(
    extra: BuiltinExtraSource,
    onSignedIn: () -> Unit,
    onSignedOut: () -> Unit,
    onRemove: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var fields by remember(extra) { mutableStateOf(emptyList<SourceField>()) }
    var settings by remember(extra) { mutableStateOf(emptyList<SourceSetting>()) }
    var busy by remember(extra) { mutableStateOf(false) }
    var error by remember(extra) { mutableStateOf<String?>(null) }
    var statusNote by remember(extra) { mutableStateOf<String?>(null) }
    var activeCancel by remember(extra) { mutableStateOf<SignInCancellation?>(null) }
    val signedIn = extra.accountName != null

    LaunchedEffect(extra, signedIn) {
        withContext(Dispatchers.IO) {
            fields = runCatching { extra.signInFields() }.getOrDefault(emptyList())
            settings = runCatching { extra.settings() }.getOrDefault(emptyList())
        }
    }

    DisposableEffect(extra) {
        onDispose {
            activeCancel?.cancel()
            activeCancel?.close()
            activeCancel = null
        }
    }

    Section(stringResource(R.string.prefs_builtin_account_section))
    if (signedIn) {
        SignedInAccountBlock(
            accountName = extra.accountName,
            busy = busy,
            onSignOut = {
                busy = true
                error = null
                scope.launch {
                    try {
                        withContext(Dispatchers.IO) { extra.signOut() }
                        onSignedOut()
                    } catch (err: IOException) {
                        error = err.message
                    } finally {
                        busy = false
                    }
                }
            },
        )
    } else if (fields.isNotEmpty()) {
        FormSignInBlock(
            fields = fields,
            busy = busy,
            error = error,
            onSubmit = { values ->
                busy = true
                error = null
                scope.launch {
                    try {
                        withContext(Dispatchers.IO) { extra.signInWith(values) }
                        onSignedIn()
                    } catch (err: IOException) {
                        error = err.message
                    } finally {
                        busy = false
                    }
                }
            },
        )
    } else {
        FlowSignInBlock(
            busy = busy,
            statusNote = statusNote,
            error = error,
            onStart = {
                busy = true
                error = null
                statusNote = null
                val cancel = SignInCancellation()
                activeCancel = cancel
                scope.launch {
                    runFlowSignIn(
                        extra = extra,
                        cancel = cancel,
                        onOpen = { url -> scope.launch(Dispatchers.Main) { runCatching { uriHandler.openUri(url) } } },
                        onSay = { text -> scope.launch(Dispatchers.Main) { statusNote = text } },
                        onSignedIn = onSignedIn,
                        onError = { error = it },
                    )
                    if (activeCancel === cancel) activeCancel = null
                    busy = false
                }
            },
            onCancel = { activeCancel?.cancel() },
        )
    }

    if (settings.isNotEmpty()) {
        Section(stringResource(R.string.prefs_source_settings_section))
        BuiltinSettingsGroup(
            settings = settings,
            onSet = { id, value ->
                scope.launch {
                    try {
                        settings = withContext(Dispatchers.IO) { extra.setSetting(id, value) }
                    } catch (err: IOException) {
                        error = err.message
                    }
                }
            },
        )
    }

    Spacer(Modifier.height(16.dp))
    OutlinedButton(
        onClick = onRemove,
        modifier = Modifier.padding(horizontal = 16.dp).testTag("prefs.builtin.remove"),
    ) {
        Text(stringResource(R.string.prefs_builtin_remove))
    }
}

@Suppress("LongParameterList") // callback bundle for async sign-in steps
private suspend fun runFlowSignIn(
    extra: BuiltinExtraSource,
    cancel: SignInCancellation,
    onOpen: (String) -> Unit,
    onSay: (String) -> Unit,
    onSignedIn: () -> Unit,
    onError: (String?) -> Unit,
) {
    try {
        withContext(Dispatchers.IO) {
            extra.signIn(cancel) { step ->
                when (step) {
                    is SourceSignInStep.Open -> onOpen(step.url)
                    is SourceSignInStep.Say -> onSay(step.text)
                }
            }
        }
        onSignedIn()
    } catch (err: IOException) {
        onError(err.message)
    } finally {
        cancel.close()
    }
}

@Composable
private fun SignedInAccountBlock(
    accountName: String?,
    busy: Boolean,
    onSignOut: () -> Unit,
) {
    val label =
        if (!accountName.isNullOrBlank()) {
            stringResource(R.string.prefs_builtin_signed_in_as, accountName)
        } else {
            stringResource(R.string.prefs_builtin_signed_in)
        }
    Note(label)
    OutlinedButton(
        onClick = onSignOut,
        enabled = !busy,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp).testTag("prefs.builtin.signout"),
    ) {
        Text(stringResource(R.string.prefs_builtin_sign_out))
    }
}

@Composable
private fun FormSignInBlock(
    fields: List<SourceField>,
    busy: Boolean,
    error: String?,
    onSubmit: (List<Pair<String, String>>) -> Unit,
) {
    val values =
        remember(fields) {
            mutableStateMapOf<String, String>().apply {
                fields.forEach { put(it.id, it.value) }
            }
        }
    Column(Modifier.padding(horizontal = 16.dp)) {
        fields.forEach { field ->
            val placeholder = field.placeholder.takeIf(String::isNotBlank)
            OutlinedTextField(
                value = values[field.id].orEmpty(),
                onValueChange = { updated -> values[field.id] = updated },
                label = { Text(field.label) },
                placeholder = placeholder?.let { hint -> { Text(hint) } },
                singleLine = true,
                enabled = !busy,
                visualTransformation =
                    if (field.secret) PasswordVisualTransformation() else VisualTransformation.None,
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("prefs.builtin.field.${field.id}"),
            )
        }
        error?.let { msg ->
            Spacer(Modifier.height(4.dp))
            Text(msg, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
        Spacer(Modifier.height(8.dp))
        Button(
            onClick = { onSubmit(fields.map { it.id to values[it.id].orEmpty() }) },
            enabled = !busy,
            modifier = Modifier.testTag("prefs.builtin.signin"),
        ) {
            Text(stringResource(if (busy) R.string.prefs_builtin_signing_in else R.string.prefs_builtin_sign_in))
        }
    }
}

@Composable
private fun FlowSignInBlock(
    busy: Boolean,
    statusNote: String?,
    error: String?,
    onStart: () -> Unit,
    onCancel: () -> Unit,
) {
    Column(Modifier.padding(horizontal = 16.dp)) {
        statusNote?.let { note ->
            Text(note, style = MaterialTheme.typography.bodyMedium)
            Spacer(Modifier.height(8.dp))
        }
        error?.let { msg ->
            Text(msg, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
            Spacer(Modifier.height(8.dp))
        }
        Row {
            Button(
                onClick = onStart,
                enabled = !busy,
                modifier = Modifier.testTag("prefs.builtin.signin"),
            ) {
                Text(stringResource(if (busy) R.string.prefs_builtin_signing_in else R.string.prefs_builtin_sign_in))
            }
            if (busy) {
                Spacer(Modifier.width(8.dp))
                OutlinedButton(onClick = onCancel) {
                    Text(stringResource(R.string.prefs_builtin_cancel))
                }
            }
        }
    }
}

@Composable
private fun BuiltinSettingsGroup(
    settings: List<SourceSetting>,
    onSet: (id: String, value: String) -> Unit,
) {
    var picking by remember { mutableStateOf<Pair<SourceSetting, SourceSettingValue.Choice>?>(null) }
    Group {
        settings.forEach { setting ->
            when (val value = setting.value) {
                is SourceSettingValue.Toggle -> {
                    SwitchRow(
                        title = setting.label,
                        summary = "",
                        checked = value.on,
                        tag = "prefs.builtin.setting.${setting.id}",
                        onChange = { on -> onSet(setting.id, if (on) "1" else "0") },
                    )
                }

                is SourceSettingValue.Choice -> {
                    val chosenLabel =
                        value.options.firstOrNull { it.id == value.value }?.label ?: value.value
                    NavRow(
                        title = setting.label,
                        summary = chosenLabel,
                        tag = "prefs.builtin.setting.${setting.id}",
                        onClick = { picking = setting to value },
                    )
                }

                is SourceSettingValue.Text -> {
                    StatRow(label = setting.label, value = value.text)
                }
            }
        }
    }
    picking?.let { (setting, choice) ->
        AlertDialog(
            onDismissRequest = { picking = null },
            title = { Text(setting.label) },
            text = {
                Column {
                    choice.options.forEach { option ->
                        ListItem(
                            headlineContent = { Text(option.label) },
                            modifier =
                                Modifier.clickable {
                                    picking = null
                                    onSet(setting.id, option.id)
                                },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { picking = null }) {
                    Text(stringResource(R.string.prefs_builtin_cancel))
                }
            },
        )
    }
}
