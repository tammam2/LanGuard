plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.languard.drop"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.languard.drop"
        minSdk = 21
        targetSdk = 35
    }

    flavorDimensions += "device"
    productFlavors {
        create("phone") {
            dimension = "device"
            applicationId = "com.languard.drop"
            minSdk = 26
            versionCode = 211
            versionName = "2.1.1"
            buildConfigField("boolean", "IS_TV", "false")
            buildConfigField("String", "DEVICE_TYPE", "\"phone\"")
            buildConfigField("String", "APK_ASSET_PREFIX", "\"LanGuard-Android-v\"")
            buildConfigField("String", "APK_DOWNLOAD_PREFIX", "\"LanGuard-Drop-v\"")
        }
        create("tv") {
            dimension = "device"
            applicationId = "com.languard.drop.tv"
            minSdk = 21
            versionCode = 211
            versionName = "2.1.1"
            buildConfigField("boolean", "IS_TV", "true")
            buildConfigField("String", "DEVICE_TYPE", "\"tv\"")
            buildConfigField("String", "APK_ASSET_PREFIX", "\"LanGuard-TV-v\"")
            buildConfigField("String", "APK_DOWNLOAD_PREFIX", "\"LanGuard-TV-v\"")
        }
    }

    signingConfigs {
        create("release") {
            val keystorePath = System.getenv("KEYSTORE_PATH")
                ?: (findProperty("KEYSTORE_PATH") as? String)
                ?: "languard-release.jks"
            val storePwd = System.getenv("KEYSTORE_PASSWORD")
                ?: (findProperty("KEYSTORE_PASSWORD") as? String)
            val alias = System.getenv("KEY_ALIAS")
                ?: (findProperty("KEY_ALIAS") as? String)
            val keyPwd = System.getenv("KEY_PASSWORD")
                ?: (findProperty("KEY_PASSWORD") as? String)

            val keystoreFile = file(keystorePath)
            if (keystoreFile.exists() && !storePwd.isNullOrBlank() && !alias.isNullOrBlank() && !keyPwd.isNullOrBlank()) {
                storeFile = keystoreFile
                storePassword = storePwd
                keyAlias = alias
                keyPassword = keyPwd
            }
            enableV1Signing = true
            enableV2Signing = true
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            val releaseConfig = signingConfigs.getByName("release")
            if (releaseConfig.storeFile?.exists() == true &&
                !releaseConfig.storePassword.isNullOrBlank() &&
                !releaseConfig.keyAlias.isNullOrBlank() &&
                !releaseConfig.keyPassword.isNullOrBlank()
            ) {
                // Persistent release keystore so future APKs update smoothly in-place without uninstalling
                signingConfig = releaseConfig
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.09.03")
    implementation(composeBom)

    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.6")
    implementation("androidx.activity:activity-compose:1.9.2")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.documentfile:documentfile:1.0.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("com.google.zxing:core:3.5.3")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
