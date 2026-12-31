const quiet = new Set(['class_directive_deprecated', 'const_tag_deprecated']);
export default {
  onwarn: (w, handler) => quiet.has(w.code) || handler(w),
};
