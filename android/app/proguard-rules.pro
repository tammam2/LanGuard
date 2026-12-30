# LanGuard Drop — Release R8 / ProGuard Rules

# Keep LanGuard app classes, BuildConfig, Service, and BroadcastReceiver
-keep class com.languard.drop.** { *; }
-keep class com.languard.drop.BuildConfig { *; }
-keep public class com.languard.drop.MainActivity
-keep public class com.languard.drop.LanGuardApp
-keep public class com.languard.drop.LanGuardDropService
-keep public class com.languard.drop.InstallResultReceiver

# Keep Kotlin metadata & coroutines
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod,SourceFile,LineNumberTable
-keepclassmembers class kotlinx.coroutines.** { volatile <fields>; }
-dontwarn kotlinx.coroutines.**

# Keep Jetpack Compose runtime / UI / Material3 internals used via reflection
-keepclassmembers class * extends androidx.compose.runtime.Composer { *; }
-dontwarn androidx.compose.**

# Keep org.json (Android SDK + unit tests)
-keep class org.json.** { *; }
-dontwarn org.json.**

# Keep ZXing QR code encoder
-keep class com.google.zxing.** { *; }
-dontwarn com.google.zxing.**

# Keep AndroidX FileProvider & DocumentFile
-keep class androidx.core.content.FileProvider { *; }
-keep class androidx.documentfile.provider.** { *; }

# Keep Parcelable creators & enums
-keepclassmembers class * implements android.os.Parcelable {
    public static final ** CREATOR;
}
-keepclassmembers enum * {
    public static **[] values();
    public static ** valueOf(java.lang.String);
}

# Silence optional JDK/desktop references from transitive deps
-dontwarn java.awt.**
-dontwarn javax.imageio.**
-dontwarn javax.naming.**
-dontwarn sun.misc.**
