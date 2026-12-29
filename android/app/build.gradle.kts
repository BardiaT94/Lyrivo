plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.bardiat94.lyrivo"
    compileSdk = 36
    defaultConfig {
        applicationId = "io.github.bardiat94.lyrivo"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.0.1"
        ndk { abiFilters += "arm64-v8a" }
    }
    buildTypes {
        // The proof stands beside the app that comes later.
        debug { applicationIdSuffix = ".proof" }
    }
}
