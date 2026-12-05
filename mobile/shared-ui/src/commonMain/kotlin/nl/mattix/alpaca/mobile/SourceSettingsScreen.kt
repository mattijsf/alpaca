// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp

/**
 * Shared strings for [BuiltinSourceSettingsContent], allowing OS shells to supply localized copy
 * while defaulting to clean English in `commonMain`.
 */
@Immutable
data class SourceSettingsStrings(
    val accountSection: String = "Account",
    val settingsSection: String = "Settings",
    val signedIn: String = "Signed in",
    val signedInAs: (String) -> String = { name -> "Signed in as $name" },
    val signIn: String = "Sign in",
    val signingIn: String = "Signing in…",
    val signOut: String = "Sign out",
    val cancel: String = "Cancel",
    val removeSource: String = "Remove source",
)

/**
 * Shared Compose Multiplatform UI (`commonMain`) for managing a built-in Rust music source:
 * signed-in status, credential form or browser/code sign-in, source settings (toggles, choices,
 * read-only text), and removing the source.
 *
 * Rendered identically on Android and iOS.
 */
@Composable
fun BuiltinSourceSettingsContent(
    signedIn: Boolean,
    accountName: String?,
    fields: List<SignInFieldVm>,
    settings: List<SourceSettingVm>,
    busy: Boolean,
    statusNote: String?,
    error: String?,
    onFormSignIn: (List<Pair<String, String>>) -> Unit,
    onFlowSignInStart: () -> Unit,
    onFlowSignInCancel: () -> Unit,
    onSignOut: () -> Unit,
    onSetSetting: (id: String, value: String) -> Unit,
    onRemove: () -> Unit,
    strings: SourceSettingsStrings = SourceSettingsStrings(),
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        SectionHeader(strings.accountSection)

        if (signedIn) {
            SignedInBlock(
                accountName = accountName,
                busy = busy,
                strings = strings,
                onSignOut = onSignOut,
            )
        } else if (fields.isNotEmpty()) {
            FormSignInBlock(
                fields = fields,
                busy = busy,
                error = error,
                strings = strings,
                onSubmit = onFormSignIn,
            )
        } else {
            FlowSignInBlock(
                busy = busy,
                statusNote = statusNote,
                error = error,
                strings = strings,
                onStart = onFlowSignInStart,
                onCancel = onFlowSignInCancel,
            )
        }

        if (settings.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            SectionHeader(strings.settingsSection)
            SourceSettingsList(
                settings = settings,
                cancelLabel = strings.cancel,
                onSet = onSetSetting,
            )
        }

        Spacer(Modifier.height(16.dp))
        OutlinedButton(
            onClick = onRemove,
            modifier = Modifier.padding(horizontal = 16.dp).testTag("prefs.builtin.remove"),
        ) {
            Text(strings.removeSource)
        }
    }
}

@Composable
private fun SectionHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 8.dp),
    )
}

@Composable
private fun SignedInBlock(
    accountName: String?,
    busy: Boolean,
    strings: SourceSettingsStrings,
    onSignOut: () -> Unit,
) {
    val label = if (!accountName.isNullOrBlank()) strings.signedInAs(accountName) else strings.signedIn
    Text(
        text = label,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
    )
    OutlinedButton(
        onClick = onSignOut,
        enabled = !busy,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).testTag("prefs.builtin.signout"),
    ) {
        Text(strings.signOut)
    }
}

@Composable
private fun FormSignInBlock(
    fields: List<SignInFieldVm>,
    busy: Boolean,
    error: String?,
    strings: SourceSettingsStrings,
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
            Text(if (busy) strings.signingIn else strings.signIn)
        }
    }
}

@Composable
private fun FlowSignInBlock(
    busy: Boolean,
    statusNote: String?,
    error: String?,
    strings: SourceSettingsStrings,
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
                Text(if (busy) strings.signingIn else strings.signIn)
            }
            if (busy) {
                Spacer(Modifier.width(8.dp))
                OutlinedButton(onClick = onCancel) {
                    Text(strings.cancel)
                }
            }
        }
    }
}

@Composable
private fun SourceSettingsList(
    settings: List<SourceSettingVm>,
    cancelLabel: String,
    onSet: (id: String, value: String) -> Unit,
) {
    var picking by remember { mutableStateOf<Pair<SourceSettingVm, SettingValueVm.Choice>?>(null) }

    Column(modifier = Modifier.fillMaxWidth()) {
        settings.forEachIndexed { idx, setting ->
            when (val value = setting.value) {
                is SettingValueVm.Toggle -> {
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .clickable { onSet(setting.id, if (value.on) "0" else "1") }
                                .padding(horizontal = 16.dp, vertical = 12.dp)
                                .testTag("prefs.builtin.setting.${setting.id}"),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = setting.label,
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.weight(1f),
                        )
                        Switch(
                            checked = value.on,
                            onCheckedChange = { on -> onSet(setting.id, if (on) "1" else "0") },
                        )
                    }
                }

                is SettingValueVm.Choice -> {
                    val chosenLabel =
                        value.options.firstOrNull { it.firstOrNull() == value.picked }?.getOrNull(1)
                            ?: value.picked
                    Column(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .clickable { picking = setting to value }
                                .padding(horizontal = 16.dp, vertical = 12.dp)
                                .testTag("prefs.builtin.setting.${setting.id}"),
                    ) {
                        Text(text = setting.label, style = MaterialTheme.typography.bodyLarge)
                        if (chosenLabel.isNotEmpty()) {
                            Text(
                                text = chosenLabel,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                is SettingValueVm.Text -> {
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(text = setting.label, style = MaterialTheme.typography.bodyLarge)
                        Text(
                            text = value.text,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            if (idx < settings.lastIndex) {
                HorizontalDivider(modifier = Modifier.padding(horizontal = 16.dp))
            }
        }
    }

    picking?.let { (setting, choice) ->
        AlertDialog(
            onDismissRequest = { picking = null },
            title = { Text(setting.label) },
            text = {
                Column {
                    choice.options.forEach { pair ->
                        val optionId = pair.firstOrNull() ?: return@forEach
                        val optionLabel = pair.getOrNull(1) ?: optionId
                        ListItem(
                            headlineContent = { Text(optionLabel) },
                            modifier =
                                Modifier.clickable {
                                    picking = null
                                    onSet(setting.id, optionId)
                                },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { picking = null }) {
                    Text(cancelLabel)
                }
            },
        )
    }
}
