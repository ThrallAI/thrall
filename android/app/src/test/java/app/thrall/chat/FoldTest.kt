package app.thrall.chat

import org.junit.Assert.assertEquals
import org.junit.Test

class FoldTest {
    private fun step(key: String, status: String, turn: String = "t1") =
        ChatItem.Step(key, turn, tool = "shell", title = "Step $key", status = status)

    private fun reply(key: String, turn: String?) = ChatItem.Message(key, turn, fromUser = false, text = "x", streaming = false)

    @Test
    fun stepsSideBySideFoldIntoOneBlock() {
        val rows = Fold.rows(listOf(reply("m1", "t1"), step("a", "ok"), step("b", "ok"), reply("m2", "t1"), step("c", "running")))
        assertEquals(listOf("m1", "steps-a", "m2", "steps-c"), rows.map { it.key })
        assertEquals(2, (rows[1] as Folded.Steps).steps.size)
    }

    @Test
    fun aBlockKeepsItsKeyAsStepsJoin() {
        assertEquals(Fold.rows(listOf(step("a", "ok"))).single().key, Fold.rows(listOf(step("a", "ok"), step("b", "running"))).single().key)
    }

    @Test
    fun theLineShowsTheLatestStepWhileWorkingAndACountWhenDone() {
        assertEquals(StepsLine(true, "Step b", 0), Fold.line(listOf(step("a", "ok"), step("b", "running")), working = false))
        assertEquals(StepsLine(false, "2 steps", 1), Fold.line(listOf(step("a", "ok"), step("b", "error")), working = false))
        assertEquals("1 step", Fold.line(listOf(step("a", "ok")), working = false).text)
        assertEquals(StepsLine(true, "Step a", 0), Fold.line(listOf(step("a", "ok")), working = true))
    }

    @Test
    fun onlyEachTurnsLastReplyIsAnAnswer() {
        val items = listOf(reply("m1", "t1"), step("a", "ok"), reply("m2", "t1"), reply("m3", "t2"), reply("m4", null))
        assertEquals(setOf("m2", "m3", "m4"), Fold.answers(items))
    }
}
