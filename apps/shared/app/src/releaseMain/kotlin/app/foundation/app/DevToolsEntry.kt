package app.foundation.app

import androidx.compose.runtime.Composable

@Composable
internal fun WithDevTools(app: @Composable () -> Unit) = app()
