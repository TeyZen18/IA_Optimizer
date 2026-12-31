package io.teyzen.iaoptimizer.core

import android.content.Context
import androidx.annotation.StringRes

/**
 * Acceso estático a strings de recursos para vistas que no reciben Context.
 * Inicializado por IAOptimizerApp antes de que cualquier Activity o Service lo use.
 */
object Str {
    private lateinit var ctx: Context

    fun init(context: Context) {
        ctx = context.applicationContext
    }

    fun get(@StringRes res: Int): String = ctx.getString(res)

    fun getFormat(@StringRes res: Int, vararg args: Any): String = ctx.getString(res, *args)
}
