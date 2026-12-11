// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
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

@Composable
fun localSourceSettingsStrings(): SourceSettingsStrings {
    val s = LocalAlpacaStrings.current
    return SourceSettingsStrings(
        accountSection = s.sourceAccount,
        settingsSection = s.sourceSettings,
        signedIn = s.sourceSignedIn,
        signedInAs = { name -> "${s.sourceSignedIn} · $name" },
        signIn = s.sourceSignIn,
        signingIn = s.sourceSigningIn,
        signOut = s.sourceSignOut,
        cancel = s.commonCancel,
        removeSource = s.sourceRemove,
    )
}

/**
 * Shared Compose Multiplatform UI (`commonMain`) for managing a built-in Rust music source:
 * signed-in status, credential form or browser/code sign-in, source settings (toggles, choices,
 * read-only text), and removing the source.
 *
 * Styled with [AlpacaTokens] via [AlpacaPrefsGroup] / [AlpacaPrefsSection] so Android and iOS
 * look and behave identically.
 */
@Composable
fun BuiltinSourceSettingsContent(
    account: SourceAccountVm,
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
    strings: SourceSettingsStrings = localSourceSettingsStrings(),
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        when (account) {
            SourceAccountVm.NoAccount -> Unit

            is SourceAccountVm.SignedIn -> {
                AlpacaPrefsSection(strings.accountSection)
                SignedInBlock(
                    accountName = account.name,
                    busy = busy,
                    strings = strings,
                    onSignOut = onSignOut,
                )
            }

            SourceAccountVm.SignedOut -> {
                AlpacaPrefsSection(strings.accountSection)
                if (fields.isNotEmpty()) {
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
            }
        }

        if (settings.isNotEmpty()) {
            AlpacaPrefsSection(strings.settingsSection)
            SourceSettingsList(
                settings = settings,
                cancelLabel = strings.cancel,
                onSet = onSetSetting,
            )
        }

        Spacer(Modifier.height(16.dp))
        AlpacaSecondaryButton(
            text = strings.removeSource,
            onClick = onRemove,
            modifier = Modifier.padding(horizontal = 16.dp).testTag("prefs.builtin.remove"),
        )
    }
}

@Composable
private fun SignedInBlock(
    accountName: String?,
    busy: Boolean,
    strings: SourceSettingsStrings,
    onSignOut: () -> Unit,
) {
    val label = if (!accountName.isNullOrBlank()) strings.signedInAs(accountName) else strings.signedIn
    AlpacaPrefsNote(label)
    AlpacaSecondaryButton(
        text = strings.signOut,
        onClick = onSignOut,
        enabled = !busy,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).testTag("prefs.builtin.signout"),
    )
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
    AlpacaPrefsGroup(modifier = Modifier.padding(horizontal = 16.dp)) {
        Column(Modifier.padding(16.dp)) {
            fields.forEach { field ->
                AlpacaTextField(
                    value = values[field.id].orEmpty(),
                    onValueChange = { updated -> values[field.id] = updated },
                    label = field.label,
                    placeholder = field.placeholder,
                    secret = field.secret,
                    enabled = !busy,
                    inputTag = "prefs.builtin.field.${field.id}",
                    modifier = Modifier.padding(vertical = 6.dp),
                )
            }
            error?.let { msg ->
                Spacer(Modifier.height(6.dp))
                Text(msg, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
            }
            Spacer(Modifier.height(10.dp))
            AlpacaPrimaryButton(
                text = if (busy) strings.signingIn else strings.signIn,
                onClick = { onSubmit(fields.map { it.id to values[it.id].orEmpty() }) },
                enabled = !busy,
                modifier = Modifier.testTag("prefs.builtin.signin"),
            )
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
    AlpacaPrefsGroup(modifier = Modifier.padding(horizontal = 16.dp)) {
        Column(Modifier.padding(16.dp)) {
            statusNote?.let { note ->
                Text(note, color = LocalAlpacaPalette.current.text, style = MaterialTheme.typography.bodyMedium)
                Spacer(Modifier.height(8.dp))
            }
            error?.let { msg ->
                Text(msg, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                Spacer(Modifier.height(8.dp))
            }
            Row {
                AlpacaPrimaryButton(
                    text = if (busy) strings.signingIn else strings.signIn,
                    onClick = onStart,
                    enabled = !busy,
                    modifier = Modifier.testTag("prefs.builtin.signin"),
                )
                if (busy) {
                    Spacer(Modifier.width(8.dp))
                    AlpacaSecondaryButton(text = strings.cancel, onClick = onCancel)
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

    AlpacaPrefsGroup(modifier = Modifier.padding(horizontal = 16.dp)) {
        settings.forEach { setting ->
            when (val value = setting.value) {
                is SettingValueVm.Toggle -> {
                    AlpacaPrefsSwitchRow(
                        title = setting.label,
                        summary = "",
                        checked = value.on,
                        tag = "prefs.builtin.setting.${setting.id}",
                        onChange = { on -> onSet(setting.id, if (on) "1" else "0") },
                    )
                }

                is SettingValueVm.Choice -> {
                    val chosenLabel =
                        value.options.firstOrNull { it.firstOrNull() == value.picked }?.getOrNull(1)
                            ?: value.picked
                    AlpacaPrefsNavRow(
                        title = setting.label,
                        summary = chosenLabel,
                        tag = "prefs.builtin.setting.${setting.id}",
                        selected = false,
                        onClick = { picking = setting to value },
                    )
                }

                is SettingValueVm.Text -> {
                    AlpacaPrefsStatRow(label = setting.label, value = value.text)
                }
            }
        }
    }

    picking?.let { (setting, choice) ->
        AlpacaChoiceDialog(
            title = setting.label,
            options =
                choice.options.mapNotNull { pair ->
                    val optionId = pair.firstOrNull() ?: return@mapNotNull null
                    optionId to (pair.getOrNull(1) ?: optionId)
                },
            selectedId = choice.picked,
            cancelLabel = cancelLabel,
            onSelect = { optionId -> onSet(setting.id, optionId) },
            onDismiss = { picking = null },
        )
    }
}
