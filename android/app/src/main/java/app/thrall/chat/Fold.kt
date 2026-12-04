package app.thrall.chat

/** What the chat draws: rows, with each run of steps side by side folded into one block. */
sealed interface Folded {
    val key: String

    data class One(val item: ChatItem) : Folded {
        override val key: String get() = item.key
    }

    /** Steps next to each other, named by the first so the block keeps its key as more join. */
    data class Steps(val steps: List<ChatItem.Step>) : Folded {
        override val key: String get() = Fold.STEPS_KEY + steps.first().key
    }
}

/** A block's one line: what it's on now while working, or how many steps it took. */
data class StepsLine(val working: Boolean, val text: String, val failed: Int)

/** Folding steps, and which replies get Read aloud. Pure, so it's tested on its own. */
object Fold {
    fun rows(items: List<ChatItem>): List<Folded> {
        val out = ArrayList<Folded>()
        var run = ArrayList<ChatItem.Step>()
        for (item in items) {
            if (item is ChatItem.Step) {
                run.add(item)
                continue
            }
            if (run.isNotEmpty()) {
                out.add(Folded.Steps(run))
                run = ArrayList()
            }
            out.add(Folded.One(item))
        }
        if (run.isNotEmpty()) out.add(Folded.Steps(run))
        return out
    }

    fun line(steps: List<ChatItem.Step>, working: Boolean): StepsLine {
        val failed = steps.count { it.status == "error" }
        val now = steps.lastOrNull { it.status == "running" }
        if ((working || now != null) && steps.isNotEmpty()) return StepsLine(true, (now ?: steps.last()).title, failed)
        return StepsLine(false, if (steps.size == 1) "1 step" else "${steps.size} steps", failed)
    }

    /** Thrall's last reply in each turn: the answer, the only one with Read aloud. */
    fun answers(items: List<ChatItem>): Set<String> {
        val last = LinkedHashMap<String, String>()
        val out = HashSet<String>()
        for (item in items) {
            if (item !is ChatItem.Message || item.fromUser) continue
            val turn = item.turn
            if (turn == null) out.add(item.key) else last[turn] = item.key
        }
        return out + last.values
    }

    const val STEPS_KEY = "steps-"
    const val WORKING = "Working…"
    const val WORKED = "Worked"
    const val FAILED = "failed"
}
