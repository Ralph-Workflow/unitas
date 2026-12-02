using System.Globalization;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeText : MonoBehaviour
    {
        private const string BestFitObjectName = "ProbeBestFitText";
        private const string MissingGlyphObjectName = "ProbeMissingGlyphText";
        private const string MixedSizeObjectName = "ProbeMixedSizeText";
        private const string PlainObjectName = "ProbePlainText";
        private const int ShrinkInterval = 15;
        private const float ShrinkStep = 40f;
        private const float MinimumWidth = 120f;

        private Text? _bestFit;
        private Text? _missingGlyph;
        private Text? _mixedSize;
        private Text? _plain;
        private RectTransform? _bestFitRect;
        private float _width = 480f;
        private int _frame;
        private int _resolvedSize = -1;
        private float _mixedWidth = -1f;
        private float _plainWidth = -1f;
        private bool _diagnosticLogged;
        private bool _widthsCompared;

        private new void Start()
        {
            _bestFit = FindText(BestFitObjectName);
            _missingGlyph = FindText(MissingGlyphObjectName);
            _mixedSize = FindText(MixedSizeObjectName);
            _plain = FindText(PlainObjectName);
            if (_bestFit == null || _missingGlyph == null || _mixedSize == null || _plain == null)
            {
                Debug.Log("[probe] text objects missing");
                return;
            }

            // The size runs only lay out as rich text, and the scene carries no rich text flag.
            _mixedSize.richText = true;
            _bestFitRect = _bestFit.GetComponent<RectTransform>();
            if (_bestFitRect == null)
            {
                _bestFitRect = _bestFit.gameObject.AddComponent<RectTransform>();
            }

            Debug.Log("[probe] text best fit configured " + _bestFit.bestFit + " min " + _bestFit.resizeTextMin.ToString(CultureInfo.InvariantCulture) + " max " + _bestFit.resizeTextMax.ToString(CultureInfo.InvariantCulture));
            Debug.Log("[probe] text ready");
        }

        private new void Update()
        {
            _frame++;
            ShrinkBestFitRect();
            LogBestFitSize();
            LogFallbackDiagnostic();
            LogLayoutWidths();
        }

        private void ShrinkBestFitRect()
        {
            if (_bestFitRect == null || _frame % ShrinkInterval != 0)
            {
                return;
            }

            float width = _width - ShrinkStep;
            if (width < MinimumWidth)
            {
                return;
            }

            _width = width;
            Vector2 size = _bestFitRect.sizeDelta;
            _bestFitRect.sizeDelta = new Vector2(width, size.y);
        }

        private void LogBestFitSize()
        {
            if (_bestFit == null)
            {
                return;
            }

            int size = _bestFit.resolvedFontSize;
            if (size == _resolvedSize)
            {
                return;
            }

            if (_resolvedSize < 0)
            {
                Debug.Log("[probe] text best fit font size " + size.ToString(CultureInfo.InvariantCulture));
            }
            else
            {
                Debug.Log("[probe] text best fit font resized " + _resolvedSize.ToString(CultureInfo.InvariantCulture) + " to " + size.ToString(CultureInfo.InvariantCulture));
            }

            _resolvedSize = size;
        }

        private void LogFallbackDiagnostic()
        {
            if (_missingGlyph == null || _diagnosticLogged)
            {
                return;
            }

            string diagnostic = _missingGlyph.lastFallbackDiagnostic;
            if (string.IsNullOrEmpty(diagnostic))
            {
                return;
            }

            _diagnosticLogged = true;
            Debug.Log("[probe] text fallback diagnostic " + diagnostic);
        }

        private void LogLayoutWidths()
        {
            if (_mixedSize == null || _plain == null)
            {
                return;
            }

            float mixed = _mixedSize.layoutWidth;
            if (mixed > 0f && mixed != _mixedWidth)
            {
                _mixedWidth = mixed;
                Debug.Log("[probe] text layout width mixed " + mixed.ToString("F3", CultureInfo.InvariantCulture));
            }

            float plain = _plain.layoutWidth;
            if (plain > 0f && plain != _plainWidth)
            {
                _plainWidth = plain;
                Debug.Log("[probe] text layout width plain " + plain.ToString("F3", CultureInfo.InvariantCulture));
            }

            if (!_widthsCompared && _mixedWidth > 0f && _plainWidth > 0f && _mixedWidth > _plainWidth)
            {
                _widthsCompared = true;
                Debug.Log("[probe] text mixed width exceeds plain");
            }
        }

        private static Text? FindText(string objectName)
        {
            GameObject? owner = GameObject.Find(objectName);
            return owner == null ? null : owner.GetComponent<Text>();
        }
    }
}
