# Keep JNI bridge class and all native entry points
-keepclasseswithmembernames class com.spoiberia.app.bridge.SpoIberiaNative {
    native <methods>;
}
-keep class com.spoiberia.app.bridge.SpoIberiaNative { *; }

# Keep kotlinx.serialization models and generated serializers
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class com.spoiberia.app.bridge.**$$serializer { *; }
-keepclassmembers class com.spoiberia.app.bridge.** {
    *** Companion;
    kotlinx.serialization.KSerializer serializer(...);
}
-keep class com.spoiberia.app.bridge.** { *; }
