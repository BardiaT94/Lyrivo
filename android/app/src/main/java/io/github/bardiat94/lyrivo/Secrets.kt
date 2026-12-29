package io.github.bardiat94.lyrivo

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The sessions, in files only this app can read, sealed with a key that never leaves the Keystore. */
object Secrets {
    private const val KEY = "sessions"
    private const val HOW = "AES/GCM/NoPadding"
    private const val IV = 12

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(KEY, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    /** The first account's id is empty. */
    private fun file(app: Context, id: String) = File(File(app.filesDir, "sessions").apply { mkdirs() }, "session-$id")

    @Synchronized
    fun load(app: Context, id: String): ByteArray? {
        val file = file(app, id).takeIf { it.exists() } ?: return null
        val all = file.readBytes()
        return try {
            Cipher.getInstance(HOW).run {
                init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, all, 0, IV))
                doFinal(all, IV, all.size - IV)
            }
        } catch (e: GeneralSecurityException) {
            // The key is gone, after a restore for example: nobody can read this any more.
            file.delete()
            null
        }
    }

    @Synchronized
    fun save(app: Context, id: String, session: ByteArray) {
        val file = file(app, id)
        val part = File(file.path + ".part")
        Cipher.getInstance(HOW).run {
            init(Cipher.ENCRYPT_MODE, key())
            part.writeBytes(iv + doFinal(session))
        }
        check(part.renameTo(file)) { "the session could not be written" }
    }

    @Synchronized
    fun delete(app: Context, id: String) {
        file(app, id).delete()
    }
}
