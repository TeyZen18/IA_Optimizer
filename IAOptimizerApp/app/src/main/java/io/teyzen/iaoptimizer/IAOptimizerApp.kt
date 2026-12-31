package io.teyzen.iaoptimizer

import android.app.Application
import io.teyzen.iaoptimizer.core.Str

class IAOptimizerApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Str.init(this)
    }
}
