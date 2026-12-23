package app.thrall.data

import android.content.Context

/**
 * What's typed in a chat's message bar and not sent yet, one per chat: kept on the phone, so going
 * back, opening a picture or closing the app doesn't lose it. Sending empties the bar, and that
 * clears it here.
 */
class Drafts(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun get(session: String): String = prefs.getString(session, null) ?: ""

    fun set(session: String, text: String) {
        if (text.isBlank()) prefs.edit().remove(session).apply() else prefs.edit().putString(session, text).apply()
    }

    companion object {
        const val PREFS = "drafts"
    }
}
