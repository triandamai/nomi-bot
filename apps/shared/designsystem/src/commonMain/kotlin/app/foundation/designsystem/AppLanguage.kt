package app.foundation.designsystem

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ProvidedValue

/** The language texts are shown in. */
expect object AppLanguage {
    /** Such as `en` or `id`. */
    val current: String
        @Composable get

    /** Null means the language of the device. */
    @Composable
    infix fun provides(language: String?): ProvidedValue<*>
}
