mergeInto(LibraryManager.library, {
  eglGetPlatformDisplay__deps: ['eglGetDisplay'],
  eglGetPlatformDisplay__sig: 'iiii',
  eglGetPlatformDisplay: function (platform, nativeDisplay, attribList) {
    return _eglGetDisplay(nativeDisplay);
  },

  eglCreatePlatformWindowSurface__deps: ['eglCreateWindowSurface'],
  eglCreatePlatformWindowSurface__sig: 'iiiii',
  eglCreatePlatformWindowSurface: function (display, config, nativeWindow, attribList) {
    return _eglCreateWindowSurface(display, config, nativeWindow, attribList);
  },
});
