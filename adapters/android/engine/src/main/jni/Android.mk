LOCAL_PATH := $(call my-dir)
ENGINE_ROOT := $(LOCAL_PATH)/../../../../../..

include $(CLEAR_VARS)
LOCAL_MODULE := hp_ffi
LOCAL_SRC_FILES := $(ENGINE_ROOT)/target/android-libs/$(TARGET_ARCH_ABI)/libhp_ffi.so
include $(PREBUILT_SHARED_LIBRARY)

include $(CLEAR_VARS)
LOCAL_MODULE := hp_android
LOCAL_SRC_FILES := bridge.c
LOCAL_C_INCLUDES := $(ENGINE_ROOT)/include
LOCAL_CFLAGS := -std=c11 -Wall -Wextra -Werror
LOCAL_SHARED_LIBRARIES := hp_ffi
include $(BUILD_SHARED_LIBRARY)
