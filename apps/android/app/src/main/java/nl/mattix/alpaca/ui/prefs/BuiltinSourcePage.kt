// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.shared.SignInCancellation
import nl.mattix.alpaca.core.shared.SourceAccount
import nl.mattix.alpaca.core.shared.SourceField
import nl.mattix.alpaca.core.shared.SourceSetting
import nl.mattix.alpaca.core.shared.SourceSettingValue
import nl.mattix.alpaca.core.shared.SourceSignInStep
import nl.mattix.alpaca.mobile.BuiltinSourceSettingsContent
import nl.mattix.alpaca.mobile.SettingValueVm
import nl.mattix.alpaca.mobile.SignInFieldVm
import nl.mattix.alpaca.mobile.SourceAccountVm
import nl.mattix.alpaca.mobile.SourceSettingVm
import nl.mattix.alpaca.mobile.SourceSettingsStrings
import nl.mattix.alpaca.state.BuiltinExtraSource
import java.io.IOException

/**
 * Thin Android adapter mounting the shared Compose Multiplatform [BuiltinSourceSettingsContent]
 * for an in-process built-in Rust music source.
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
    var fields by remember(extra) { mutableStateOf(emptyList<SignInFieldVm>()) }
    var settings by remember(extra) { mutableStateOf(emptyList<SourceSettingVm>()) }
    var busy by remember(extra) { mutableStateOf(false) }
    var error by remember(extra) { mutableStateOf<String?>(null) }
    var statusNote by remember(extra) { mutableStateOf<String?>(null) }
    var activeCancel by remember(extra) { mutableStateOf<SignInCancellation?>(null) }
    val accountVm = extra.account.toVm()

    LaunchedEffect(extra, accountVm) {
        withContext(Dispatchers.IO) {
            fields = runCatching { extra.signInFields().map(SourceField::toVm) }.getOrDefault(emptyList())
            settings = runCatching { extra.settings().map(SourceSetting::toVm) }.getOrDefault(emptyList())
        }
    }

    DisposableEffect(extra) {
        onDispose {
            // Only signal cancellation here; runFlowSignIn closes the handle once IO returns.
            activeCancel?.cancel()
            activeCancel = null
        }
    }

    val signedInAsTemplate = stringResource(R.string.prefs_builtin_signed_in_as, "%s")
    val strings =
        SourceSettingsStrings(
            accountSection = stringResource(R.string.prefs_builtin_account_section),
            settingsSection = stringResource(R.string.prefs_source_settings_section),
            signedIn = stringResource(R.string.prefs_builtin_signed_in),
            signedInAs = { name -> signedInAsTemplate.replace("%s", name) },
            signIn = stringResource(R.string.prefs_builtin_sign_in),
            signingIn = stringResource(R.string.prefs_builtin_signing_in),
            signOut = stringResource(R.string.prefs_builtin_sign_out),
            cancel = stringResource(R.string.prefs_builtin_cancel),
            removeSource = stringResource(R.string.prefs_builtin_remove),
        )

    BuiltinSourceSettingsContent(
        account = accountVm,
        fields = fields,
        settings = settings,
        busy = busy,
        statusNote = statusNote,
        error = error,
        strings = strings,
        onFormSignIn = { values ->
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
        onFlowSignInStart = {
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
        onFlowSignInCancel = { activeCancel?.cancel() },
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
        onSetSetting = { id, value ->
            scope.launch {
                try {
                    settings = withContext(Dispatchers.IO) { extra.setSetting(id, value).map(SourceSetting::toVm) }
                } catch (err: IOException) {
                    error = err.message
                }
            }
        },
        onRemove = onRemove,
    )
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

private fun SourceAccount.toVm(): SourceAccountVm =
    when (this) {
        SourceAccount.None -> SourceAccountVm.NoAccount
        SourceAccount.Out -> SourceAccountVm.SignedOut
        is SourceAccount.In -> SourceAccountVm.SignedIn(who)
    }

private fun SourceField.toVm(): SignInFieldVm =
    SignInFieldVm(
        id = id,
        label = label,
        placeholder = placeholder,
        secret = secret,
        value = value,
    )

private fun SourceSetting.toVm(): SourceSettingVm =
    SourceSettingVm(
        id = id,
        label = label,
        value =
            when (val v = value) {
                is SourceSettingValue.Toggle -> {
                    SettingValueVm.Toggle(on = v.on)
                }

                is SourceSettingValue.Choice -> {
                    SettingValueVm.Choice(
                        picked = v.value,
                        options = v.options.map { listOf(it.id, it.label) },
                    )
                }

                is SourceSettingValue.Text -> {
                    SettingValueVm.Text(text = v.text)
                }
            },
    )
