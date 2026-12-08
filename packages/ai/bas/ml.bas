'===============================================================================
' QBNex Standard Library - ml ('$IMPORT:'ml')
'===============================================================================
' Classic machine learning, like scikit-learn. Data are tensors: X is
' (samples, features), y is (samples) with class numbers 0, 1, 2, ... for
' classifiers or values for regressors. A fitted model is a handle.
'
'   ML_Split x, y, 0.2, xTrain, xTest, yTrain, yTest
'   model = ML_RandomForest(xTrain, yTrain)
'   PRINT ML_Score(model, xTest, yTest)               ' accuracy, or R^2
'   pred = ML_Predict(model, xTest)
'   PRINT ML_Metric("f1", yTest, pred)
'   Tensor_Print ML_Confusion(yTest, pred)
'
' Models: ML_LinearRegression, ML_Ridge, ML_Logistic, ML_KNN, ML_NaiveBayes,
' ML_DecisionTree, ML_RandomForest (classify 0 makes the last three
' regressors), ML_KMeans, ML_PCA, ML_StandardScaler, ML_MinMaxScaler.
' ML_Param reads what a model learned ("coef", "centroids", ...; ML_Info$ lists them).
'===============================================================================

'$IMPORT:'tensor'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_fit& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL x AS LONG, BYVAL y AS LONG, BYVAL a AS DOUBLE, BYVAL b AS DOUBLE, BYVAL c AS DOUBLE, BYVAL d AS DOUBLE)
    FUNCTION qb_ml_fitted_apply& (BYVAL h AS LONG, BYVAL x AS LONG, BYVAL op AS LONG)
    FUNCTION qb_ml_fitted_score# (BYVAL h AS LONG, BYVAL x AS LONG, BYVAL y AS LONG)
    FUNCTION qb_ml_fitted_param& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_fitted_info&& (BYVAL h AS LONG)
    SUB qb_ml_fitted_free (BYVAL h AS LONG)
    FUNCTION qb_ml_split& (BYVAL x AS LONG, BYVAL y AS LONG, BYVAL fraction AS DOUBLE, BYVAL shuffle AS LONG)
    FUNCTION qb_ml_metric# (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL yTrue AS LONG, BYVAL yPred AS LONG)
    FUNCTION qb_ml_confusion& (BYVAL yTrue AS LONG, BYVAL yPred AS LONG, BYVAL classes AS LONG)
    FUNCTION qb_ml_cross_val# (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL x AS LONG, BYVAL y AS LONG, BYVAL folds AS LONG, BYVAL a AS DOUBLE, BYVAL b AS DOUBLE, BYVAL c AS DOUBLE, BYVAL d AS DOUBLE)
END DECLARE

' Fits a model by name with up to four settings (see each ML_ function for their meaning).
FUNCTION ML_Fit& (kind AS STRING, x AS LONG, y AS LONG, OPTIONAL a AS DOUBLE = 0, OPTIONAL b AS DOUBLE = 0, OPTIONAL c AS DOUBLE = 0, OPTIONAL d AS DOUBLE = 0)
    ML_Fit& = MLx_H&(qb_ml_fit&(_OFFSET(kind), LEN(kind), x, y, a, b, c, d))
END FUNCTION

' ---------------------------------------------------------------- models

' Least squares: y = X coef + intercept (y may have several columns).
FUNCTION ML_LinearRegression& (x AS LONG, y AS LONG)
    ML_LinearRegression& = ML_Fit&("linear", x, y)
END FUNCTION

' Least squares with an L2 penalty alpha on the coefficients.
FUNCTION ML_Ridge& (x AS LONG, y AS LONG, OPTIONAL alpha AS DOUBLE = 1)
    ML_Ridge& = ML_Fit&("ridge", x, y, alpha)
END FUNCTION

' Logistic (softmax) regression for 2 or more classes.
FUNCTION ML_Logistic& (x AS LONG, y AS LONG, OPTIONAL lr AS DOUBLE = 0.1, OPTIONAL epochs AS LONG = 300, OPTIONAL l2 AS DOUBLE = 0)
    ML_Logistic& = ML_Fit&("logistic", x, y, lr, CDBL(epochs), l2)
END FUNCTION

' k nearest neighbours: a vote of the k closest rows (classify 0: their mean).
FUNCTION ML_KNN& (x AS LONG, y AS LONG, OPTIONAL k AS LONG = 5, OPTIONAL classify AS LONG = -1)
    ML_KNN& = ML_Fit&("knn", x, y, CDBL(k), -(classify <> 0))
END FUNCTION

' Gaussian naive Bayes classifier.
FUNCTION ML_NaiveBayes& (x AS LONG, y AS LONG)
    ML_NaiveBayes& = ML_Fit&("naive_bayes", x, y)
END FUNCTION

' CART decision tree; maxDepth 0 = no limit.
FUNCTION ML_DecisionTree& (x AS LONG, y AS LONG, OPTIONAL maxDepth AS LONG = 0, OPTIONAL minSplit AS LONG = 2, OPTIONAL classify AS LONG = -1)
    ML_DecisionTree& = ML_Fit&("tree", x, y, CDBL(maxDepth), CDBL(minSplit), -(classify <> 0))
END FUNCTION

' Random forest of trees on bootstrap samples; features 0 = the usual subset size.
FUNCTION ML_RandomForest& (x AS LONG, y AS LONG, OPTIONAL trees AS LONG = 100, OPTIONAL maxDepth AS LONG = 0, OPTIONAL features AS LONG = 0, OPTIONAL classify AS LONG = -1)
    ML_RandomForest& = ML_Fit&("forest", x, y, CDBL(trees), CDBL(maxDepth), CDBL(features), -(classify <> 0))
END FUNCTION

' k-means clustering (k-means++ start, best of tries runs). ML_Predict gives cluster numbers.
FUNCTION ML_KMeans& (x AS LONG, k AS LONG, OPTIONAL maxIter AS LONG = 300, OPTIONAL tries AS LONG = 10)
    ML_KMeans& = ML_Fit&("kmeans", x, 0, CDBL(k), CDBL(maxIter), CDBL(tries))
END FUNCTION

' Principal component analysis to components dimensions (ML_Transform projects).
FUNCTION ML_PCA& (x AS LONG, components AS LONG)
    ML_PCA& = ML_Fit&("pca", x, 0, CDBL(components))
END FUNCTION

' Scales every column to mean 0 and standard deviation 1 (ML_Transform applies it).
FUNCTION ML_StandardScaler& (x AS LONG)
    ML_StandardScaler& = ML_Fit&("standard_scaler", x, 0)
END FUNCTION

' Scales every column to low .. high.
FUNCTION ML_MinMaxScaler& (x AS LONG, OPTIONAL low AS DOUBLE = 0, OPTIONAL high AS DOUBLE = 1)
    ML_MinMaxScaler& = ML_Fit&("minmax_scaler", x, 0, low, high)
END FUNCTION

' ---------------------------------------------------------------- using models

' Predicted classes or values (cluster numbers for k-means).
FUNCTION ML_Predict& (model AS LONG, x AS LONG)
    ML_Predict& = MLx_H&(qb_ml_fitted_apply&(model, x, 0))
END FUNCTION

' Class probabilities, (samples, classes).
FUNCTION ML_PredictProba& (model AS LONG, x AS LONG)
    ML_PredictProba& = MLx_H&(qb_ml_fitted_apply&(model, x, 1))
END FUNCTION

' Scaled data (scalers), projected data (PCA) or distances to the centroids (k-means).
FUNCTION ML_Transform& (model AS LONG, x AS LONG)
    ML_Transform& = MLx_H&(qb_ml_fitted_apply&(model, x, 2))
END FUNCTION

FUNCTION ML_InverseTransform& (model AS LONG, x AS LONG)
    ML_InverseTransform& = MLx_H&(qb_ml_fitted_apply&(model, x, 3))
END FUNCTION

' Accuracy for classifiers, R^2 for regressors.
FUNCTION ML_Score# (model AS LONG, x AS LONG, y AS LONG)
    ML_Score# = MLx_Num#(qb_ml_fitted_score#(model, x, y))
END FUNCTION

' What a model learned, by name ("coef", "intercept", "centroids", "components",
' "explained_variance_ratio", "feature_importances", "mean", ...).
FUNCTION ML_Param& (model AS LONG, paramName AS STRING)
    ML_Param& = MLx_H&(qb_ml_fitted_param&(model, _OFFSET(paramName), LEN(paramName)))
END FUNCTION

' "Kind: name1, name2, ..." of a fitted model.
FUNCTION ML_Info$ (model AS LONG)
    ML_Info$ = MLx_Text$(qb_ml_fitted_info&&(model))
END FUNCTION

SUB ML_Free (model AS LONG)
    qb_ml_fitted_free model
END SUB

' ---------------------------------------------------------------- data and scores

' Splits rows into a training and a test part (testFraction of the rows, shuffled).
SUB ML_Split (x AS LONG, y AS LONG, testFraction AS DOUBLE, xTrain AS LONG, xTest AS LONG, yTrain AS LONG, yTest AS LONG, OPTIONAL shuffle AS LONG = -1)
    DIM r AS LONG, sh AS LONG
    IF shuffle THEN sh = 1
    r = qb_ml_split&(x, y, testFraction, sh)
    MLx_Sync
    IF r <> 4 THEN EXIT SUB
    xTrain = qb_ml_handle&(0)
    xTest = qb_ml_handle&(1)
    yTrain = qb_ml_handle&(2)
    yTest = qb_ml_handle&(3)
END SUB

' A score of predictions: "accuracy", "precision", "recall", "f1" (macro;
' add "_micro" or "_weighted"), "mse", "rmse", "mae", "r2", "log_loss"
' (yPred = probabilities), "roc_auc" (yPred = scores, two classes).
FUNCTION ML_Metric# (metricName AS STRING, yTrue AS LONG, yPred AS LONG)
    ML_Metric# = MLx_Num#(qb_ml_metric#(_OFFSET(metricName), LEN(metricName), yTrue, yPred))
END FUNCTION

FUNCTION ML_Accuracy# (yTrue AS LONG, yPred AS LONG)
    ML_Accuracy# = ML_Metric#("accuracy", yTrue, yPred)
END FUNCTION

' Counts of (true class, predicted class); classes 0 = from the data.
FUNCTION ML_Confusion& (yTrue AS LONG, yPred AS LONG, OPTIONAL classes AS LONG = 0)
    ML_Confusion& = MLx_H&(qb_ml_confusion&(yTrue, yPred, classes))
END FUNCTION

' k-fold cross validation of a model kind (as ML_Fit); returns the mean score.
' ML_CrossValScores$ gives each fold's score.
FUNCTION ML_CrossVal# (kind AS STRING, x AS LONG, y AS LONG, OPTIONAL folds AS LONG = 5, OPTIONAL a AS DOUBLE = 0, OPTIONAL b AS DOUBLE = 0, OPTIONAL c AS DOUBLE = 0, OPTIONAL d AS DOUBLE = 0)
    ML_CrossVal# = MLx_Num#(qb_ml_cross_val#(_OFFSET(kind), LEN(kind), x, y, folds, a, b, c, d))
END FUNCTION

' The scores of each fold of the last ML_CrossVal: "0.95,0.9,...".
FUNCTION ML_CrossValScores$ ()
    ML_CrossValScores$ = MLx_Text$(0)
END FUNCTION
