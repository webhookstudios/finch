package io.github.webhookstudios.finch.core

/** Finch's shared Rust code (rust/src/lib.rs): one door, JSON in and out. May block. */
object Native {
    init {
        System.loadLibrary("finch_mobile")
    }

    @JvmStatic
    external fun call(method: String, args: String): String
}
