package com.spoiberia.app.ui

import android.content.Context
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

suspend fun writeTextToUri(context: Context, uri: Uri, content: String) =
    withContext(Dispatchers.IO) {
        val out = context.contentResolver.openOutputStream(uri, "wt")
            ?: throw IllegalStateException("Could not open output stream")
        out.use { it.write(content.toByteArray(Charsets.UTF_8)) }
    }

suspend fun readTextFromUri(context: Context, uri: Uri): String =
    withContext(Dispatchers.IO) {
        val input = context.contentResolver.openInputStream(uri)
            ?: throw IllegalStateException("Could not open input stream")
        input.bufferedReader(Charsets.UTF_8).use { it.readText() }
    }

fun detectFormatFromName(name: String?): String =
    if (name.orEmpty().lowercase().endsWith(".json")) "json" else "csv"
