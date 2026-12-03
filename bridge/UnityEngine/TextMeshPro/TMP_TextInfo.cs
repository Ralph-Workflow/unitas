namespace TMPro
{
    public class TMP_TextInfo
    {
        public int characterCount { get; internal set; }

        public int wordCount { get; internal set; }

        public int lineCount { get; internal set; }

        public void Clear()
        {
            characterCount = 0;
            wordCount = 0;
            lineCount = 0;
        }
    }
}
